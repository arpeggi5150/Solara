//! The versions a package can go back to: the last [`KEEP`] before the installed one, kept on this
//! computer so that going back needs no network.
//!
//! `<dir>/<package id>/<version>/` holds that version's files as they were installed, laid out as
//! under the plugin root, and `kept.json`, its record entry with every file's SHA-256. A version is
//! kept only when every file still has the hash it was installed with, and goes back in through the
//! same checked, all-or-none swap as an update.

use std::path::{Path, PathBuf};

use soundcraft_delta::{safe_relative, sha256_file};

use crate::install::Unpacked;
use crate::record::InstalledPackage;
use crate::version::is_newer;

/// How many versions before the installed one are kept.
pub const KEEP: usize = 2;
const ENTRY: &str = "kept.json";
const MAX_ENTRY_BYTES: u64 = 4 << 20;

/// The folder of kept versions.
#[derive(Clone, Debug)]
pub struct Kept {
    dir: PathBuf,
}

impl Kept {
    pub fn new(dir: PathBuf) -> Self {
        Kept { dir }
    }

    fn package_dir(&self, id: &str) -> Result<PathBuf, String> {
        single(id).map(|n| self.dir.join(n))
    }

    /// Keep `p`, the installed version, before another one replaces it. `Ok(false)`: a file isn't
    /// as it was installed, so this version can't be offered later.
    pub fn save(&self, p: &InstalledPackage) -> Result<bool, String> {
        let home = self.package_dir(&p.id)?;
        let dest = home.join(single(&p.version)?);
        let part = home.join("saving");
        remove(&part)?;
        for f in p.bundles.iter().flat_map(|b| &b.files) {
            let rel = safe_relative(&f.path)?;
            let (from, to) = (p.root.join(&rel), part.join(&rel));
            if let Some(dir) = to.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("couldn't create {} ({e})", dir.display()))?;
            }
            if std::fs::copy(&from, &to).is_err() || sha256_file(&to)? != f.sha256 {
                remove(&part)?;
                return Ok(false);
            }
        }
        std::fs::create_dir_all(&part).map_err(|e| format!("couldn't create {} ({e})", part.display()))?;
        let json = serde_json::to_vec_pretty(p).map_err(|e| e.to_string())?;
        std::fs::write(part.join(ENTRY), json).map_err(|e| format!("couldn't write {ENTRY} ({e})"))?;
        remove(&dest)?;
        std::fs::rename(&part, &dest).map_err(|e| format!("couldn't keep version {} ({e})", p.version))?;
        Ok(true)
    }

    /// The versions `id` can go back to from version `installed`, newest first.
    pub fn versions(&self, id: &str, installed: &str) -> Vec<String> {
        let mut v: Vec<String> = self.all(id).into_iter().filter(|v| is_newer(installed, v)).collect();
        v.sort_by(|a, b| if is_newer(a, b) { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater });
        v.truncate(KEEP);
        v
    }

    fn all(&self, id: &str) -> Vec<String> {
        let Ok(home) = self.package_dir(id) else { return Vec::new() };
        let entries = std::fs::read_dir(home).into_iter().flatten().flatten();
        entries.filter(|e| e.path().join(ENTRY).is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()
    }

    /// A kept version, ready for [`crate::install::plan_install`]: its record entry and its files,
    /// copied into `stage`. Refused when a file has changed since it was kept.
    pub fn open(&self, id: &str, version: &str, stage: &Path) -> Result<(InstalledPackage, Vec<Unpacked>), String> {
        let dir = self.package_dir(id)?.join(single(version)?);
        let file = dir.join(ENTRY);
        let size = std::fs::metadata(&file).map_err(|_| format!("version {version} isn't kept on this computer"))?.len();
        if size > MAX_ENTRY_BYTES {
            return Err(format!("the kept version {version} is unreadable"));
        }
        let bytes = std::fs::read(&file).map_err(|e| format!("the kept version {version} is unreadable ({e})"))?;
        let entry: InstalledPackage = serde_json::from_slice(&bytes).map_err(|e| format!("the kept version {version} is unreadable ({e})"))?;
        if entry.id != id || entry.version != version {
            return Err(format!("the kept version {version} is unreadable"));
        }
        let mut unpacked = Vec::new();
        for b in &entry.bundles {
            safe_relative(&b.path)?;
            let mut files = Vec::new();
            for f in &b.files {
                let rel = safe_relative(&f.path)?;
                if !Path::new(&f.path).starts_with(&b.path) {
                    return Err(format!("the kept version {version} is unreadable"));
                }
                let to = stage.join(&rel);
                if let Some(d) = to.parent() {
                    std::fs::create_dir_all(d).map_err(|e| format!("couldn't create {} ({e})", d.display()))?;
                }
                if std::fs::copy(dir.join(&rel), &to).is_err() || sha256_file(&to)? != f.sha256 {
                    return Err(format!("the kept version {version} is damaged"));
                }
                files.push((f.path.clone(), to, f.sha256.clone()));
            }
            unpacked.push(Unpacked { format: b.format, bundle: b.path.clone(), files });
        }
        Ok((entry, unpacked))
    }

    /// After a change to version `installed`: delete what can't be gone back to any more.
    pub fn prune(&self, id: &str, installed: &str) {
        let keep = self.versions(id, installed);
        let Ok(home) = self.package_dir(id) else { return };
        for v in self.all(id).iter().filter(|v| !keep.contains(v)) {
            let _ = std::fs::remove_dir_all(home.join(v));
        }
    }

    /// The package was removed: delete its kept versions.
    pub fn forget(&self, id: &str) {
        if let Ok(home) = self.package_dir(id) {
            let _ = std::fs::remove_dir_all(home);
        }
    }
}

/// `name` when it is one plain folder name (an id or a version comes from a file).
fn single(name: &str) -> Result<&str, String> {
    let plain =
        !name.is_empty() && !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'));
    if plain { Ok(name) } else { Err(format!("{name:?} can't be used as a folder name")) }
}

fn remove(dir: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("couldn't clear {} ({e})", dir.display())),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{FileEntry, Format};
    use crate::record::InstalledBundle;
    use soundcraft_delta::sha256_bytes;

    const BIN: &str = "VST3/A.vst3/Contents/A.vst3";

    fn put(root: &Path, version: &str) -> InstalledPackage {
        let p = root.join(BIN);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, version).unwrap();
        let file = FileEntry { path: BIN.into(), size: version.len() as u64, sha256: sha256_bytes(version.as_bytes()) };
        let bundles = vec![InstalledBundle { format: Format::Vst3, path: "VST3/A.vst3".into(), files: vec![file] }];
        InstalledPackage { id: "a".into(), name: "A".into(), version: version.into(), root: root.into(), bundles }
    }

    #[test]
    fn keeps_the_last_two_and_gives_them_back_whole() {
        let dir = std::env::temp_dir().join(format!("solara-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (root, kept) = (dir.join("root"), Kept::new(dir.join("kept")));
        for (now, next) in [("1.8.0", "1.9.0"), ("1.9.0", "1.10.0"), ("1.10.0", "2.0.0")] {
            assert!(kept.save(&put(&root, now)).unwrap());
            kept.prune("a", next);
        }
        assert_eq!(kept.versions("a", "2.0.0"), ["1.10.0", "1.9.0"]);
        assert_eq!(kept.versions("a", "1.10.0"), ["1.9.0"], "only older versions");
        assert!(kept.open("a", "1.8.0", &dir.join("s0")).is_err(), "pruned");

        let (entry, files) = kept.open("a", "1.9.0", &dir.join("s1")).unwrap();
        assert_eq!((entry.version.as_str(), files.len()), ("1.9.0", 1));
        assert_eq!(std::fs::read(&files[0].files[0].1).unwrap(), b"1.9.0");

        // A kept file that changed is refused; so is a name that leaves the folder.
        std::fs::write(dir.join("kept/a/1.9.0").join(BIN), "changed").unwrap();
        assert!(kept.open("a", "1.9.0", &dir.join("s2")).unwrap_err().contains("damaged"));
        for bad in ["..", "../a", "a/b", "", ".x"] {
            assert!(kept.open(bad, "1.9.0", &dir.join("s3")).is_err() && kept.open("a", bad, &dir.join("s3")).is_err(), "{bad}");
        }

        // An installed file someone changed: not kept, and nothing half-saved is offered.
        let p = put(&root, "2.0.0");
        std::fs::write(root.join(BIN), "patched").unwrap();
        assert!(!kept.save(&p).unwrap());
        assert_eq!(kept.versions("a", "3.0.0"), ["1.10.0", "1.9.0"]);
        kept.forget("a");
        assert!(kept.versions("a", "3.0.0").is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
