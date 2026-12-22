//! API keys. The Keychain keeps them encrypted for the signed-in person.
use security_framework::passwords;

const SERVICE: &str = "Riplet";
const NOT_FOUND: i32 = -25300;

pub fn save(origin: &str, key: &str) -> Result<(), String> {
    passwords::set_generic_password(SERVICE, origin, key.as_bytes())
        .map_err(|_| "The Keychain could not save the API key.".into())
}

pub fn load(origin: &str) -> Option<String> {
    let key = passwords::get_generic_password(SERVICE, origin).ok()?;
    String::from_utf8(key).ok().filter(|key| !key.is_empty())
}

pub fn forget(origin: &str) -> Result<(), String> {
    match passwords::delete_generic_password(SERVICE, origin) {
        Err(error) if error.code() != NOT_FOUND => {
            Err("The Keychain could not remove the API key.".into())
        }
        _ => Ok(()),
    }
}
