//! The keyring of the desktop, such as GNOME Keyring or KWallet.
use secret_service::blocking::SecretService;
use secret_service::EncryptionType;
use std::collections::HashMap;

fn attributes(origin: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", "riplet"), ("server", origin)])
}

fn service() -> Option<SecretService<'static>> {
    SecretService::connect(EncryptionType::Dh).ok()
}

pub fn save(origin: &str, key: &str) -> Result<(), String> {
    let store = || {
        let service = service()?;
        let keyring = service.get_default_collection().ok()?;
        keyring.unlock().ok()?;
        keyring
            .create_item(
                &format!("Riplet: {origin}"),
                attributes(origin),
                key.as_bytes(),
                true,
                "text/plain",
            )
            .ok()?;
        Some(())
    };
    store().ok_or_else(|| "Riplet could not save the API key. Is a keyring set up?".into())
}

pub fn load(origin: &str) -> Option<String> {
    let service = service()?;
    let found = service.search_items(attributes(origin)).ok()?;
    let item = found.unlocked.into_iter().chain(found.locked).next()?;
    item.unlock().ok()?;
    String::from_utf8(item.get_secret().ok()?).ok()
}

pub fn forget(origin: &str) -> Result<(), String> {
    // Without a keyring there is nothing to remove.
    let Some(service) = service() else {
        return Ok(());
    };
    let failed = |_| "Riplet could not remove the API key.".to_owned();
    let found = service.search_items(attributes(origin)).map_err(failed)?;
    for item in found.unlocked.iter().chain(&found.locked) {
        item.unlock().and_then(|()| item.delete()).map_err(failed)?;
    }
    Ok(())
}
