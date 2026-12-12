// SPDX-License-Identifier: AGPL-3.0-or-later
//! Remote switch for a locally bundled seasonal card.

use std::{
    io::Read,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const URL: &str = "https://raw.githubusercontent.com/gnntttn/F-Studio/cutzi-live/greeting.json";

#[derive(serde::Deserialize)]
struct Greeting {
    enabled: bool,
    event: String,
    start: u64,
    end: u64,
}

fn active(bytes: &[u8], now: u64) -> bool {
    serde_json::from_slice::<Greeting>(bytes)
        .is_ok_and(|g| g.enabled && g.event == "new-year" && (g.start..g.end).contains(&now))
}

/// Check once at startup on a worker thread. A failed request hides the card.
pub fn new_year_active() -> bool {
    let Ok(response) = crate::net::get_private(URL, Duration::from_secs(5)) else {
        return false;
    };
    let mut bytes = Vec::new();
    if response
        .into_reader()
        .take(4097)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() > 4096
    {
        return false;
    }
    let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return false;
    };
    active(&bytes, now.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_known_enabled_event_in_its_window_is_shown() {
        let config = r#"{"enabled":true,"event":"new-year","start":10,"end":20}"#;
        assert!(active(config.as_bytes(), 10));
        assert!(!active(config.as_bytes(), 9));
        assert!(!active(config.as_bytes(), 20));
        assert!(!active(config.replace("true", "false").as_bytes(), 15));
        assert!(!active(config.replace("new-year", "other").as_bytes(), 15));
        assert!(!active(b"invalid", 15));
    }
}
