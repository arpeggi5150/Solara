//! Updating plugins by themselves: the switch, and the versions the person went back from
//! (`auto.json` beside the record).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const AUTO_NAME: &str = "auto.json";
const MAX_BYTES: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Auto {
    /// "Update by themselves".
    pub on: bool,
    /// Package id → the version that was left by going back. It isn't put in by itself again; the
    /// next newer one is.
    pub left: BTreeMap<String, String>,
}

impl Default for Auto {
    fn default() -> Self {
        Auto { on: true, left: BTreeMap::new() }
    }
}

impl Auto {
    /// The settings at `path`; the defaults when there are none or they can't be read.
    pub fn read(path: &Path) -> Self {
        let small = std::fs::metadata(path).is_ok_and(|m| m.len() <= MAX_BYTES);
        small.then(|| std::fs::read(path).ok()).flatten().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("couldn't create {} ({e})", dir.display()))?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).and_then(|()| std::fs::rename(&tmp, path)).map_err(|e| format!("couldn't write {} ({e})", path.display()))
    }

    /// Whether `version` of `id` may go in without a press.
    pub fn may(&self, id: &str, version: &str) -> bool {
        self.on && self.left.get(id).is_none_or(|v| v != version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_the_version_that_was_left_and_takes_the_next() {
        let path = std::env::temp_dir().join(format!("solara-auto-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut a = Auto::read(&path);
        assert!(a.may("x", "1.1.0"), "on by default");
        a.left.insert("x".into(), "1.1.0".into());
        a.write(&path).unwrap();
        let mut a = Auto::read(&path);
        assert!(!a.may("x", "1.1.0") && a.may("x", "1.2.0") && a.may("y", "1.1.0"));
        a.on = false;
        assert!(!a.may("y", "1.1.0"));
        std::fs::write(&path, "{broken").unwrap();
        assert_eq!(Auto::read(&path), Auto::default());
        let _ = std::fs::remove_file(&path);
    }
}
