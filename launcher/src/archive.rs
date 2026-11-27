//! `.tar.gz` archives: unpacking into the launcher's folders, and packing for releases.

use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use std::{
    fs,
    io::{BufReader, BufWriter},
    path::{Path, PathBuf},
};

pub fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    fs::create_dir_all(into).map_err(|e| format!("{}: {e}", into.display()))?;
    let file = fs::File::open(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    let mut tar = tar::Archive::new(GzDecoder::new(BufReader::new(file)));
    tar.set_preserve_permissions(true);
    tar.set_preserve_mtime(true);
    tar.unpack(into)
        .map_err(|e| format!("{} did not unpack: {e}", archive.display()))
}

/// One folder of an archive: `source` packed as `name`, leaving out the top-level entries
/// `skip`, with `replace` putting other bytes in place of some files (paths relative to `source`).
pub struct Folder<'a> {
    pub source: &'a Path,
    pub name: &'a str,
    pub skip: &'a [&'a str],
    pub replace: &'a [(&'a str, Vec<u8>)],
}

pub fn pack(out: &Path, folders: &[Folder]) -> Result<(), String> {
    let file = fs::File::create(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let gz = GzEncoder::new(BufWriter::new(file), Compression::new(6));
    let mut tar = tar::Builder::new(gz);
    tar.follow_symlinks(false);
    tar.mode(tar::HeaderMode::Deterministic);
    for folder in folders {
        let mut entries = Vec::new();
        walk(folder.source, folder.source, folder.skip, &mut entries)?;
        entries.sort();
        for relative in entries {
            let path = folder.source.join(&relative);
            let name = Path::new(folder.name).join(&relative);
            let key = relative.to_string_lossy().replace('\\', "/");
            if let Some((_, bytes)) = folder.replace.iter().find(|(p, _)| *p == key) {
                let mut header = tar::Header::new_gnu();
                header.set_size(bytes.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                tar.append_data(&mut header, &name, bytes.as_slice())
                    .map_err(|e| e.to_string())?;
            } else {
                tar.append_path_with_name(&path, &name)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
    }
    tar.into_inner()
        .and_then(|gz| gz.finish())
        .map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(())
}

fn walk(root: &Path, dir: &Path, skip: &[&str], out: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let relative = path.strip_prefix(root).unwrap().to_path_buf();
        if dir == root && skip.iter().any(|s| relative == Path::new(s)) {
            continue;
        }
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        out.push(relative);
        if kind.is_dir() {
            walk(root, &path, skip, out)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_skips_replaces_and_unpacks() {
        let base = std::env::temp_dir().join(format!("mors-archive-{}", std::process::id()));
        let src = base.join("src");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.txt"), "a").unwrap();
        fs::write(src.join("sub/b.txt"), "b").unwrap();
        fs::write(src.join(".local"), "skip me").unwrap();
        fs::write(src.join("record.json"), "old").unwrap();
        let out = base.join("x.tar.gz");
        pack(
            &out,
            &[Folder {
                source: &src,
                name: "versions/v1",
                skip: &[".local"],
                replace: &[("record.json", b"new".to_vec())],
            }],
        )
        .unwrap();
        let into = base.join("into");
        unpack(&out, &into).unwrap();
        let v = into.join("versions/v1");
        assert_eq!(fs::read_to_string(v.join("a.txt")).unwrap(), "a");
        assert_eq!(fs::read_to_string(v.join("sub/b.txt")).unwrap(), "b");
        assert_eq!(fs::read_to_string(v.join("record.json")).unwrap(), "new");
        assert!(!v.join(".local").exists());
        fs::remove_dir_all(base).unwrap();
    }
}
