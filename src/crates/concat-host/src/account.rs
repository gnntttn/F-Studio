// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! Public library endpoint for effect packs.

const HUB: &str = "https://concatapp.com";

/// The Hub, at an address.
#[derive(Clone, Debug)]
pub struct Hub {
    base: String,
}

impl Default for Hub {
    fn default() -> Self {
        Hub::new()
    }
}

impl Hub {
    /// The Hub itself, or the one `CONCAT_HUB` names: a copy on this
    /// machine, for whoever is building it.
    pub fn new() -> Hub {
        let base = std::env::var("CONCAT_HUB")
            .ok()
            .map(|base| base.trim().trim_end_matches('/').to_owned())
            .filter(|base| base.starts_with("http://") || base.starts_with("https://"))
            .unwrap_or_else(|| HUB.to_owned());
        Hub { base }
    }

    /// A Hub at `base`, with no slash at its end.
    pub fn at(base: &str) -> Hub {
        Hub {
            base: base.trim_end_matches('/').to_owned(),
        }
    }

    /// Where this Hub is, with no slash at its end.
    pub(crate) fn base(&self) -> &str {
        &self.base
    }

}

/// Client identifier for library requests.
pub(crate) fn agent() -> String {
    format!("Cutzi/{}", env!("CARGO_PKG_VERSION"))
}
