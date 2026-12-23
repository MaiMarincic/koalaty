//! `plugins.toml`: which plugins the user allowed and which they left off,
//! each with the fingerprint it had then. Koalaty writes it, as it writes
//! `keys.toml`.

use super::Status;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Serialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Trust {
    /// Plugin name to the fingerprint that was allowed.
    allowed: BTreeMap<String, String>,
    /// Plugin name to the fingerprint that was left off.
    off: BTreeMap<String, String>,
}

pub fn path() -> PathBuf {
    crate::config::path().with_file_name("plugins.toml")
}

impl Trust {
    /// Reads the file. A missing one allows nothing.
    pub fn load(path: &Path) -> Result<Trust> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).with_context(|| format!("in {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Trust::default()),
            Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let note = "# The plugins you allowed or left off, each as it was then. Koalaty writes this file.\n";
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let text = toml::to_string(self)?;
        // Written beside it and moved into place, so a koalaty that reads it now gets the old file or the new one.
        let mut beside = path.as_os_str().to_owned();
        beside.push(format!(".{}.tmp", std::process::id()));
        let beside = PathBuf::from(beside);
        let moved = std::fs::write(&beside, format!("{note}{text}")).and_then(|()| std::fs::rename(&beside, path));
        if moved.is_err() {
            let _ = std::fs::remove_file(&beside);
        }
        moved.with_context(|| format!("cannot write {}", path.display()))
    }

    /// Where a plugin with this fingerprint stands. One that changed since its answer waits for a new one.
    pub fn status(&self, name: &str, fingerprint: &str) -> Status {
        if self.allowed.get(name).is_some_and(|known| known == fingerprint) {
            Status::Loaded
        } else if self.off.get(name).is_some_and(|known| known == fingerprint) {
            Status::Off
        } else {
            Status::Review
        }
    }

    pub fn allow(&mut self, name: &str, fingerprint: &str) {
        self.off.remove(name);
        self.allowed.insert(name.to_string(), fingerprint.to_string());
    }

    pub fn leave_off(&mut self, name: &str, fingerprint: &str) {
        self.allowed.remove(name);
        self.off.insert(name.to_string(), fingerprint.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_kept_per_fingerprint() {
        let dir = crate::plugins::tests::scratch("trust");
        let path = dir.join("plugins.toml");
        assert_eq!(Trust::load(&path).unwrap(), Trust::default());
        let mut trust = Trust::default();
        trust.allow("one", "aa");
        trust.leave_off("two", "bb");
        trust.save(&path).unwrap();
        let read = Trust::load(&path).unwrap();
        assert_eq!(read, trust);
        assert_eq!(read.status("one", "aa"), Status::Loaded);
        assert_eq!(read.status("one", "ab"), Status::Review);
        assert_eq!(read.status("two", "bb"), Status::Off);
        assert_eq!(read.status("three", "cc"), Status::Review);
        // A new answer replaces the old one.
        trust.leave_off("one", "aa");
        assert_eq!(trust.status("one", "aa"), Status::Off);
        // Nothing is left beside the file.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::write(&path, "allowed = 3").unwrap();
        assert!(Trust::load(&path).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
