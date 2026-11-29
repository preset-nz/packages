//! A minimal, deterministic zip writer for plugin bundles: stored entries only (a bundle is a
//! few small text files, so compression buys nothing), a fixed timestamp, entries in path
//! order. The same folder always zips to the same bytes. `rhizome-cli` reads it back
//! (`plugins::unzip`), and any unzip tool does.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 1980-01-01 00:00, the zip epoch: DOS date (year-1980)<<9 | month<<5 | day.
const DOS_DATE: u16 = (1 << 5) | 1;

/// The zip of the files under `dir`, each named `<prefix>/<path under dir>`.
pub fn zip_folder(dir: &Path, prefix: &str) -> io::Result<Vec<u8>> {
    let mut files = Vec::new();
    collect(dir, Path::new(""), &mut files)?;
    files.sort();
    let mut out = Vec::new();
    let mut central = Vec::new();
    for rel in &files {
        let name = format!(
            "{prefix}/{}",
            rel.components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        );
        let data = fs::read(dir.join(rel))?;
        let crc = crc32fast::hash(&data);
        let size = u32::try_from(data.len())
            .map_err(|_| io::Error::other("a file is too big for a plain zip"))?;
        let offset = u32::try_from(out.len())
            .map_err(|_| io::Error::other("the bundle is too big for a plain zip"))?;
        // local header
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend(20u16.to_le_bytes()); // needed
        out.extend(0x0800u16.to_le_bytes()); // names are UTF-8
        out.extend(0u16.to_le_bytes()); // stored
        out.extend(0u16.to_le_bytes()); // time
        out.extend(DOS_DATE.to_le_bytes());
        out.extend(crc.to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(name.as_bytes());
        out.extend(&data);
        // central directory entry
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(0x031eu16.to_le_bytes()); // made by unix, spec 3.0
        central.extend(20u16.to_le_bytes());
        central.extend(0x0800u16.to_le_bytes());
        central.extend(0u16.to_le_bytes());
        central.extend(0u16.to_le_bytes());
        central.extend(DOS_DATE.to_le_bytes());
        central.extend(crc.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend((name.len() as u16).to_le_bytes());
        central.extend([0u8; 2 + 2 + 2 + 2]); // extra, comment, disk, internal attrs
        central.extend((0o100_644u32 << 16).to_le_bytes());
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let central_at = out.len() as u32;
    let count = files.len() as u16;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]); // disk numbers
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(central_at.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    Ok(out)
}

fn collect(root: &Path, rel: &Path, into: &mut Vec<PathBuf>) -> io::Result<()> {
    for e in fs::read_dir(root.join(rel))? {
        let e = e?;
        let rel = rel.join(e.file_name());
        let kind = e.file_type()?;
        if kind.is_dir() {
            collect(root, &rel, into)?;
        } else if kind.is_file() {
            into.push(rel);
        }
    }
    Ok(())
}
