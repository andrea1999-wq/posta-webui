//! The sound of new mail, chosen for each mailbox. Only its name travels, with the notification: each device has the same files and
//! plays its own. A mailbox that isn't in the preferences sounds as the device decides.
use std::collections::HashMap;

/// As in `webui/shared/types/sounds.ts`, `sounds.rs` of the PC app and `Sounds.kt`.
pub const SOUNDS: [&str; 7] = ["none", "bell", "chime", "drop", "marimba", "knock", "pop"];
const MOST: usize = 100;

pub fn known(s: &str) -> bool {
    SOUNDS.contains(&s)
}
pub fn valid(l: &HashMap<String, String>) -> bool {
    l.len() <= MOST && l.iter().all(|(k, s)| k.len() <= 64 && known(s))
}
/// Empty: the one of the device again.
pub fn choose(l: &mut HashMap<String, String>, mailbox: &str, sound: &str) -> bool {
    if sound.is_empty() {
        l.remove(mailbox);
        return true;
    }
    known(sound) && {
        l.insert(mailbox.into(), sound.into());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_those_every_device_has() {
        let mut l = HashMap::new();
        assert!(
            choose(&mut l, "a", "bell") && choose(&mut l, "b", "none") && !choose(&mut l, "c", "../../x") && valid(&l)
        );
        assert_eq!((l.len(), l["a"].as_str()), (2, "bell"));
        assert!(choose(&mut l, "a", "") && !l.contains_key("a"));
        l.insert("c".into(), "trumpet".into());
        assert!(!valid(&l));
    }
}
