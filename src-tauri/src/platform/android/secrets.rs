//! API keys. They are in Riplet's own folder, which other apps cannot read and no backup copies.
use std::collections::BTreeMap;
use std::path::PathBuf;

fn file() -> Option<PathBuf> {
    super::host::data().map(|data| data.join("keys.json"))
}

fn keys() -> BTreeMap<String, String> {
    file()
        .and_then(|file| std::fs::read(file).ok())
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

fn write(keys: &BTreeMap<String, String>) -> Option<()> {
    std::fs::write(file()?, serde_json::to_vec(keys).ok()?).ok()
}

pub fn save(origin: &str, key: &str) -> Result<(), String> {
    let mut keys = keys();
    keys.insert(origin.into(), key.into());
    write(&keys).ok_or_else(|| "The API key could not be saved.".into())
}

pub fn load(origin: &str) -> Option<String> {
    keys().remove(origin).filter(|key| !key.is_empty())
}

pub fn forget(origin: &str) -> Result<(), String> {
    let mut keys = keys();
    if keys.remove(origin).is_none() {
        return Ok(());
    }
    write(&keys).ok_or_else(|| "The API key could not be removed.".into())
}
