//! Documents as plain JSON files, one for each, so that people can read, copy
//! and keep them without this program.

use crate::{Error, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

pub fn lock<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// An ID is a name of a file, and may come from anywhere.
pub fn check_id(id: &str) -> Result<()> {
    let good = |it: char| it.is_ascii_alphanumeric() || it == '-' || it == '_';
    if !id.is_empty() && id.len() <= 100 && id.chars().all(good) {
        Ok(())
    } else {
        Err(Error::NotFound)
    }
}

pub fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// All or nothing, also if the power goes.
pub fn write<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    write_as(path, value, false)
}

/// Only for the eyes of this user.
pub fn write_secret<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    write_as(path, value, true)
}

fn write_as<T: Serialize>(path: &Path, value: &T, secret: bool) -> Result<()> {
    let mut text = serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?;
    text.push(b'\n');
    let next = path.with_extension("tmp");
    let mut options = File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if secret {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    #[cfg(not(unix))]
    let _ = secret;
    let mut file = options.open(&next)?;
    file.write_all(&text)?;
    file.sync_all()?;
    fs::rename(next, path)?;
    Ok(())
}

/// A folder of documents of one kind, by their IDs. Also in memory.
pub struct Folder<T> {
    path: PathBuf,
    items: Mutex<BTreeMap<String, T>>,
}

impl<T: Clone + Serialize + DeserializeOwned> Folder<T> {
    pub fn open(path: PathBuf) -> Result<Self> {
        fs::create_dir_all(&path)?;
        let mut items = BTreeMap::new();
        for entry in fs::read_dir(&path)?.flatten() {
            let file = entry.path();
            let id = file.file_stem().and_then(|it| it.to_str());
            if file.extension().is_some_and(|it| it == "json")
                && let Some(id) = id
                && let Some(item) = read(&file)
            {
                items.insert(id.to_owned(), item);
            }
        }
        Ok(Self {
            path,
            items: Mutex::new(items),
        })
    }

    pub fn all(&self) -> Vec<T> {
        lock(&self.items).values().cloned().collect()
    }

    pub fn get(&self, id: &str) -> Option<T> {
        lock(&self.items).get(id).cloned()
    }

    pub fn save(&self, id: &str, item: T) -> Result<()> {
        check_id(id)?;
        write(&self.path.join(format!("{id}.json")), &item)?;
        lock(&self.items).insert(id.to_owned(), item);
        Ok(())
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        if lock(&self.items).remove(id).is_some() {
            fs::remove_file(self.path.join(format!("{id}.json")))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_documents() {
        let path = std::env::temp_dir().join(format!("studio-store-{}", std::process::id()));
        let folder: Folder<u32> = Folder::open(path.clone()).unwrap();
        folder.save("a", 1).unwrap();
        folder.save("b", 2).unwrap();
        folder.save("a", 3).unwrap();
        folder.delete("b").unwrap();
        assert!(folder.save("../a", 1).is_err());
        let again: Folder<u32> = Folder::open(path.clone()).unwrap();
        assert_eq!((again.all(), again.get("a")), (vec![3], Some(3)));
        fs::remove_dir_all(path).unwrap();
    }
}
