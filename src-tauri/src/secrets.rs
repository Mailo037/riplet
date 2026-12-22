//! API keys. The system keeps them encrypted for the signed-in person, so they never reach
//! Riplet's database or its windows. A key belongs to one server and is sent nowhere else.
pub use crate::platform::secrets::{forget, load, save};

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_kept_for_its_own_server_only() {
        let origin = format!("https://{}.test", uuid::Uuid::new_v4());
        assert_eq!(load(&origin), None);
        save(&origin, "example-key").unwrap();
        assert_eq!(load(&origin).as_deref(), Some("example-key"));
        assert_eq!(load(&format!("{origin}:444")), None);
        forget(&origin).unwrap();
        assert_eq!(load(&origin), None);
        forget(&origin).unwrap();
    }
}
