//! Plugin bundles: where they are installed and how a tool finds one.
//!
//! A bundle is what `<app> plugin build` writes (`design/rhizome-tooling.md`, "The plugin
//! bundle"): a folder `<app>.rhizome-plugin/` holding `plugin.json` (the manifest),
//! `descriptor.json` and `AGENTS.md`, shipped as `<app>.rhizome-plugin.zip`. **One version per
//! app is installed**, in `<plugins folder>/<app>/`, and the newest wins.
//!
//! [`Plugins`] is the one lookup every tool shares (this CLI, the viewer, Strata, a Python
//! session later): [`Plugins::find`] by app id, [`Plugins::list`], [`Plugins::install`]. The
//! folder comes from [`plugins_dir`]; a test names its own with [`Plugins::new`].
//!
//! # The manifest
//!
//! ```json
//! {"rhizome-plugin": 1, "app": "atlas", "name": "Atlas", "version": "0.4.0",
//!  "extensions": ["atlas"], "contents": ["descriptor.json", "AGENTS.md"]}
//! ```
//!
//! `app` is the app's id, its file extension, and the folder it installs under, so it may
//! hold only letters, digits, `-` and `_`. `version` is text or null.
//!
//! # Versions
//!
//! [`compare_versions`]: dot-separated numbers compared as numbers (`0.10.0` is newer than
//! `0.9.0`), a `-suffix` (a pre-release) older than the same numbers without one, and no
//! version at all older than any version. Anything that doesn't start with a number is
//! treated as no version.

use std::cmp::Ordering;
use std::fmt;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering as Atomic};

use serde_json::Value as Json;

use crate::descriptor::Descriptor;

/// The environment variable that overrides the plugins folder.
pub const PLUGINS_ENV: &str = "RHIZOME_PLUGINS_DIR";

/// The manifest format this build reads (`"rhizome-plugin"`).
pub const FORMAT: u64 = 1;

/// The folder plugins are installed in: `$RHIZOME_PLUGINS_DIR`, else
/// `~/Library/Application Support/preset.nz/rhizome/plugins` on macOS,
/// `%APPDATA%\preset.nz\rhizome\plugins` on Windows and
/// `$XDG_DATA_HOME` (or `~/.local/share`) `/preset.nz/rhizome/plugins` elsewhere. With no home
/// folder to be found it falls back to `./rhizome-plugins`, so the verbs still name a place.
pub fn plugins_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(PLUGINS_ENV).filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library/Application Support"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| home().map(|h| h.join(".local/share")))
    };
    match base {
        Some(b) => b.join("preset.nz").join("rhizome").join("plugins"),
        None => PathBuf::from("rhizome-plugins"),
    }
}

/// Whether `app` can be an app id and a folder name.
pub fn valid_app(app: &str) -> bool {
    !app.is_empty()
        && app
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// An installed (or about to be installed) plugin, as its manifest says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bundle {
    pub app: String,
    pub name: String,
    pub version: Option<String>,
    pub extensions: Vec<String>,
    /// The bundle's folder.
    pub path: PathBuf,
}

impl Bundle {
    /// Reads the manifest of the bundle folder at `path`.
    pub fn read(path: &Path) -> Result<Bundle, String> {
        let manifest = path.join("plugin.json");
        let text =
            fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
        let doc: Json = serde_json::from_str(&text)
            .map_err(|e| format!("{}: not JSON: {e}", manifest.display()))?;
        match doc.get("rhizome-plugin").and_then(Json::as_u64) {
            Some(FORMAT) => {}
            Some(n) => {
                return Err(format!(
                    "{}: plugin format {n}; this build reads format {FORMAT}",
                    manifest.display()
                ));
            }
            None => {
                return Err(format!(
                    "{}: not a plugin manifest: no `rhizome-plugin` field",
                    manifest.display()
                ));
            }
        }
        let text_of = |key: &str| doc.get(key).and_then(Json::as_str).map(str::to_string);
        let app = text_of("app").ok_or_else(|| format!("{}: no `app`", manifest.display()))?;
        if !valid_app(&app) {
            return Err(format!(
                "{}: `app` is `{app}`; an app id is letters, digits, - and _",
                manifest.display()
            ));
        }
        Ok(Bundle {
            name: text_of("name").unwrap_or_else(|| app.clone()),
            version: text_of("version"),
            extensions: doc
                .get("extensions")
                .and_then(Json::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|e| e.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            app,
            path: path.to_path_buf(),
        })
    }

    /// The bundle's `descriptor.json`.
    pub fn descriptor_path(&self) -> PathBuf {
        self.path.join("descriptor.json")
    }

    /// Reads the bundle's descriptor; `Err` says why it can't be used, including a descriptor
    /// for another app than the manifest names.
    pub fn descriptor(&self) -> Result<Descriptor, String> {
        let path = self.descriptor_path();
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let d = Descriptor::parse(&text).map_err(|m| format!("{}: {m}", path.display()))?;
        if d.app != self.app {
            return Err(format!(
                "{}: the descriptor is for `{}`, the manifest for `{}`",
                path.display(),
                d.app,
                self.app
            ));
        }
        Ok(d)
    }
}

/// Newer, older or the same, as the module doc says.
pub fn compare_versions(a: Option<&str>, b: Option<&str>) -> Ordering {
    fn parse(v: Option<&str>) -> Option<(Vec<u64>, bool)> {
        let v = v?.trim().trim_start_matches('v');
        let (core, pre) = match v.split_once('-') {
            Some((c, _)) => (c, true),
            None => (v.split_once('+').map_or(v, |(c, _)| c), false),
        };
        let nums: Option<Vec<u64>> = core.split('.').map(|n| n.parse().ok()).collect();
        Some((nums?, pre))
    }
    match (parse(a), parse(b)) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some((mut x, xp)), Some((mut y, yp))) => {
            let n = x.len().max(y.len());
            x.resize(n, 0);
            y.resize(n, 0);
            // a pre-release sorts below its release
            x.cmp(&y).then(yp.cmp(&xp))
        }
    }
}

/// Why an install didn't happen.
#[derive(Debug)]
pub enum InstallError {
    /// The installed plugin is newer than this one; `--force` replaces it anyway.
    Older {
        app: String,
        installed: Option<String>,
        offered: Option<String>,
    },
    /// The source isn't a usable bundle, or copying failed.
    Bad(String),
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InstallError::Older {
                app,
                installed,
                offered,
            } => write!(
                f,
                "`{app}` {} is installed and this bundle is {}; one version per app, the newest wins. --force replaces it anyway",
                installed.as_deref().unwrap_or("(no version)"),
                offered.as_deref().unwrap_or("(no version)")
            ),
            InstallError::Bad(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for InstallError {}

/// What an install did.
#[derive(Debug)]
pub struct Installed {
    /// The plugin as installed; its `path` is the installed folder.
    pub bundle: Bundle,
    /// The version it replaced: `None` when nothing was installed before, `Some(None)` for a
    /// plugin with no version.
    pub replaced: Option<Option<String>>,
}

/// A plugins folder.
#[derive(Clone, Debug)]
pub struct Plugins {
    dir: PathBuf,
}

impl Default for Plugins {
    /// The folder [`plugins_dir`] names.
    fn default() -> Plugins {
        Plugins::new(plugins_dir())
    }
}

impl Plugins {
    pub fn new(dir: impl Into<PathBuf>) -> Plugins {
        Plugins { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The installed plugin for `app`, if its folder holds a readable manifest for that app.
    pub fn find(&self, app: &str) -> Option<Bundle> {
        if !valid_app(app) {
            return None;
        }
        Bundle::read(&self.dir.join(app))
            .ok()
            .filter(|b| b.app == app)
    }

    /// Every installed plugin, by app id. A folder without a readable manifest is skipped.
    pub fn list(&self) -> Vec<Bundle> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut all: Vec<Bundle> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                self.find(&name)
            })
            .collect();
        all.sort_by(|a, b| a.app.cmp(&b.app));
        all
    }

    /// Installs the bundle at `source`, a folder or a `.zip` of one, for its app. An installed
    /// plugin newer than this one is kept unless `force`.
    pub fn install(&self, source: &Path, force: bool) -> Result<Installed, InstallError> {
        let bad = |m: String| InstallError::Bad(m);
        fs::create_dir_all(&self.dir).map_err(|e| bad(format!("{}: {e}", self.dir.display())))?;
        let scratch = self.scratch("install");
        let result = (|| {
            let root = if source.is_dir() {
                source.to_path_buf()
            } else if source.is_file() {
                let bytes =
                    fs::read(source).map_err(|e| bad(format!("{}: {e}", source.display())))?;
                let into = scratch.join("unzipped");
                unzip(&bytes, &into).map_err(|m| bad(format!("{}: {m}", source.display())))?;
                bundle_root(&into).map_err(|m| bad(format!("{}: {m}", source.display())))?
            } else {
                return Err(bad(format!("{}: no such file or folder", source.display())));
            };
            let incoming = Bundle::read(&root).map_err(bad)?;
            incoming.descriptor().map_err(bad)?;
            let installed = self.find(&incoming.app);
            if let Some(old) = &installed
                && !force
                && compare_versions(old.version.as_deref(), incoming.version.as_deref())
                    == Ordering::Greater
            {
                return Err(InstallError::Older {
                    app: incoming.app,
                    installed: old.version.clone(),
                    offered: incoming.version,
                });
            }
            let staged = scratch.join("staged");
            copy_dir(&root, &staged).map_err(|e| bad(format!("copying the bundle: {e}")))?;
            let dest = self.dir.join(&incoming.app);
            if dest.exists() {
                fs::remove_dir_all(&dest).map_err(|e| bad(format!("{}: {e}", dest.display())))?;
            }
            fs::rename(&staged, &dest).map_err(|e| bad(format!("{}: {e}", dest.display())))?;
            Ok(Installed {
                bundle: Bundle {
                    path: dest,
                    ..incoming
                },
                replaced: installed.map(|b| b.version),
            })
        })();
        let _ = fs::remove_dir_all(&scratch);
        result
    }

    /// A hidden work folder beside the installed plugins (same filesystem, so the final
    /// step is a rename). `list` skips it: it is no app id.
    fn scratch(&self, what: &str) -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        self.dir.join(format!(
            ".{what}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Atomic::SeqCst)
        ))
    }
}

/// Copies a folder of regular files and folders. A link or anything else is refused: a
/// bundle is plain data.
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    let mut entries: Vec<_> = fs::read_dir(from)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let kind = e.file_type()?;
        let target = to.join(e.file_name());
        if kind.is_dir() {
            copy_dir(&e.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(e.path(), &target)?;
        } else {
            return Err(std::io::Error::other(format!(
                "{} isn't a plain file or folder",
                e.path().display()
            )));
        }
    }
    Ok(())
}

/// The folder in an unzipped archive that holds `plugin.json`: the top, or the one folder in it.
fn bundle_root(dir: &Path) -> Result<PathBuf, String> {
    if dir.join("plugin.json").is_file() {
        return Ok(dir.to_path_buf());
    }
    let mut folders = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir());
    match (folders.next(), folders.next()) {
        (Some(one), None) if one.path().join("plugin.json").is_file() => Ok(one.path()),
        _ => Err("no plugin.json in the zip (expected <app>.rhizome-plugin/plugin.json)".into()),
    }
}

/// The most an archive may unpack to; a plugin is a few files.
const UNZIP_LIMIT: u64 = 256 * 1024 * 1024;

fn le16(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Unpacks a zip into `into`. Reads the central directory; entries may be stored or
/// deflated; encryption, zip64 and names that leave the folder are refused.
pub fn unzip(bytes: &[u8], into: &Path) -> Result<(), String> {
    const EOCD: u32 = 0x0605_4b50;
    const CENTRAL: u32 = 0x0201_4b50;
    const LOCAL: u32 = 0x0403_4b50;
    let bad = || "not a usable zip file".to_string();
    let start = bytes.len().saturating_sub(22 + 65_535);
    let eocd = (start..=bytes.len().checked_sub(22).ok_or_else(bad)?)
        .rev()
        .find(|&i| le32(bytes, i) == Some(EOCD))
        .ok_or_else(bad)?;
    let count = le16(bytes, eocd + 10).ok_or_else(bad)?;
    let mut at = le32(bytes, eocd + 16).ok_or_else(bad)? as usize;
    fs::create_dir_all(into).map_err(|e| e.to_string())?;
    let mut total = 0u64;
    for _ in 0..count {
        if le32(bytes, at) != Some(CENTRAL) {
            return Err(bad());
        }
        let flags = le16(bytes, at + 8).ok_or_else(bad)?;
        let method = le16(bytes, at + 10).ok_or_else(bad)?;
        let crc = le32(bytes, at + 16).ok_or_else(bad)?;
        let csize = le32(bytes, at + 20).ok_or_else(bad)? as usize;
        let usize_ = le32(bytes, at + 24).ok_or_else(bad)? as u64;
        let (nlen, xlen, clen) = (
            le16(bytes, at + 28).ok_or_else(bad)?,
            le16(bytes, at + 30).ok_or_else(bad)?,
            le16(bytes, at + 32).ok_or_else(bad)?,
        );
        let local = le32(bytes, at + 42).ok_or_else(bad)? as usize;
        let name = std::str::from_utf8(bytes.get(at + 46..at + 46 + nlen).ok_or_else(bad)?)
            .map_err(|_| "a file name in the zip isn't UTF-8".to_string())?
            .to_string();
        at += 46 + nlen + xlen + clen;
        if flags & 1 != 0 {
            return Err("the zip is encrypted".into());
        }
        if csize == u32::MAX as usize || usize_ == u64::from(u32::MAX) {
            return Err("zip64 archives aren't supported".into());
        }
        let parts: Vec<&str> = name.trim_end_matches('/').split('/').collect();
        if name.is_empty()
            || name.starts_with('/')
            || name.contains('\\')
            || parts
                .iter()
                .any(|p| p.is_empty() || *p == ".." || *p == ".")
        {
            return Err(format!("`{name}` in the zip leaves the bundle's folder"));
        }
        let target = parts
            .iter()
            .fold(into.to_path_buf(), |p, part| p.join(part));
        if name.ends_with('/') {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        total += usize_;
        if total > UNZIP_LIMIT {
            return Err("the zip unpacks to more than 256 MB".into());
        }
        if le32(bytes, local) != Some(LOCAL) {
            return Err(bad());
        }
        let data_at = local
            + 30
            + le16(bytes, local + 26).ok_or_else(bad)?
            + le16(bytes, local + 28).ok_or_else(bad)?;
        let packed = bytes.get(data_at..data_at + csize).ok_or_else(bad)?;
        let data = match method {
            0 => packed.to_vec(),
            8 => {
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(packed)
                    .take(usize_ + 1)
                    .read_to_end(&mut out)
                    .map_err(|e| format!("`{name}`: {e}"))?;
                out
            }
            m => {
                return Err(format!(
                    "`{name}` is compressed with method {m}; this reads stored and deflate"
                ));
            }
        };
        if data.len() as u64 != usize_ || crc32fast::hash(&data) != crc {
            return Err(format!("`{name}` in the zip is damaged"));
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    Ok(())
}
