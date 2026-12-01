//! Where a file argument comes from: the working tree, or a git revision.
//!
//! - `<path>`: a file on disk.
//! - `git:<rev>:<path>`: that file at that revision, read with `git show`. `<path>` is
//!   relative to the current directory (or absolute), as for any argument, and is resolved to
//!   the repository's own path, so it works from any subfolder.
//! - `git:<rev>`: that revision of the *other* argument's path, for `diff` only:
//!   `rhizome diff git:HEAD~1 scene.rhizome`, `rhizome diff scene.rhizome git:main`.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    File(PathBuf),
    Git { rev: String, path: Option<PathBuf> },
}

impl Source {
    pub fn parse(arg: &str) -> Source {
        match arg.strip_prefix("git:") {
            Some(rest) => match rest.split_once(':') {
                Some((rev, path)) if !rev.is_empty() && !path.is_empty() => Source::Git {
                    rev: rev.to_string(),
                    path: Some(PathBuf::from(path)),
                },
                _ => Source::Git {
                    rev: rest.to_string(),
                    path: None,
                },
            },
            None => Source::File(PathBuf::from(arg)),
        }
    }

    /// The path this names on disk or in the repository, if it says one.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Source::File(p) => Some(p),
            Source::Git { path, .. } => path.as_deref(),
        }
    }

    /// Fills in a `git:<rev>` that has no path from `other`'s.
    pub fn resolved(&self, other: &Source) -> Result<Source, String> {
        match self {
            Source::Git { rev, path: None } => match other.path() {
                Some(p) => Ok(Source::Git {
                    rev: rev.clone(),
                    path: Some(p.to_path_buf()),
                }),
                None => Err(format!(
                    "`git:{rev}` has no path and the other side names none: write git:{rev}:<path>"
                )),
            },
            s => Ok(s.clone()),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Source::File(p) => p.display().to_string(),
            Source::Git { rev, path: Some(p) } => format!("git:{rev}:{}", p.display()),
            Source::Git { rev, path: None } => format!("git:{rev}"),
        }
    }

    pub fn read(&self) -> Result<String, String> {
        match self {
            Source::File(p) => {
                std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
            }
            Source::Git {
                rev,
                path: Some(path),
            } => git_show(rev, path),
            Source::Git { rev, path: None } => {
                Err(format!("`git:{rev}` needs a path: write git:{rev}:<path>"))
            }
        }
    }
}

/// An absolute, symlink-free form of `path` that may not exist (a file deleted since the
/// revision), and the nearest folder that does: the existing part is canonicalised, the
/// rest appended.
fn absolute(path: &Path) -> Result<(PathBuf, PathBuf), String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let mut parts: Vec<OsString> = Vec::new();
    for c in cwd.join(path).components() {
        match c {
            Component::ParentDir => {
                parts.pop();
            }
            Component::CurDir => {}
            c => parts.push(c.as_os_str().to_os_string()),
        }
    }
    let mut anchor: PathBuf = parts.iter().collect();
    let mut tail: Vec<OsString> = Vec::new();
    while !anchor.is_dir() {
        match (anchor.file_name().map(OsString::from), anchor.parent()) {
            (Some(n), Some(parent)) => {
                tail.push(n);
                anchor = parent.to_path_buf();
            }
            _ => return Err(format!("{}: no such folder", path.display())),
        }
    }
    let anchor = anchor.canonicalize().map_err(|e| e.to_string())?;
    let mut full = anchor.clone();
    full.extend(tail.iter().rev());
    Ok((anchor, full))
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    // The repo is the one around `dir`. A hook in a linked worktree exports GIT_DIR (and
    // friends), which would override that discovery and read the hook's repo instead.
    let out = Command::new("git")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("can't run git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

fn git_show(rev: &str, path: &Path) -> Result<String, String> {
    let (anchor, full) = absolute(path)?;
    let top = PathBuf::from(git(&anchor, &["rev-parse", "--show-toplevel"])?.trim());
    let rel = full.strip_prefix(&top).map_err(|_| {
        format!(
            "{} is outside the repository at {}",
            full.display(),
            top.display()
        )
    })?;
    let rel: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    git(&top, &["show", &format!("{rev}:{}", rel.join("/"))])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings() {
        assert_eq!(Source::parse("a.json"), Source::File("a.json".into()));
        assert_eq!(
            Source::parse("git:HEAD~1:dir/a.json"),
            Source::Git {
                rev: "HEAD~1".into(),
                path: Some("dir/a.json".into())
            }
        );
        assert_eq!(
            Source::parse("git:main"),
            Source::Git {
                rev: "main".into(),
                path: None
            }
        );
    }
}
