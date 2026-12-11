// SPDX-License-Identifier: AGPL-3.0-or-later

//! KLIPY's GIF and sticker catalogue. Only credentials and search parameters
//! go to the API. Media URLs are fetched separately from KLIPY's CDN.

use std::{io::Read, path::Path, time::Duration};

use serde_json::Value;

use crate::net::{self, Cause};

/// A catalogue entry with its source and preview media.
pub struct Item {
    /// Display name supplied by the catalogue.
    pub title: String,
    /// Animated GIF on KLIPY’s CDN.
    pub gif: String,
    /// Optional preview on KLIPY's CDN.
    pub poster: Option<String>,
}

/// One page of the catalogue.
pub struct Page {
    /// Entries with a usable GIF.
    pub items: Vec<Item>,
    /// Whether the API has another page.
    pub more: bool,
}

/// Why the catalogue request could not be served.
pub enum Error {
    /// The API refused the supplied key.
    Key,
    /// A provider rate limit was reached.
    Limit,
    /// A network or response error.
    Unavailable,
}

/// A KLIPY application key is an opaque path segment.
pub fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 256
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn cdn(url: &str) -> bool {
    url.starts_with("https://static.klipy.com/")
        && !url.bytes().any(|b| b.is_ascii_control() || b == b'\\')
}

fn get(url: &str, limit: u64) -> Result<Vec<u8>, Error> {
    let response = net::get_private(url, Duration::from_secs(12)).map_err(|cause| match cause {
        Cause::Status(401 | 403 | 404) if url.starts_with("https://api.klipy.com/") => Error::Key,
        Cause::Status(429) => Error::Limit,
        _ => Error::Unavailable,
    })?;
    if response.status() != 200 {
        return Err(Error::Unavailable);
    }
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Unavailable)?;
    if bytes.len() as u64 > limit {
        return Err(Error::Unavailable);
    }
    Ok(bytes)
}

fn encode(value: &str) -> String {
    use std::fmt::Write as _;
    let mut encoded = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(b));
        } else {
            let _ = write!(encoded, "%{b:02X}");
        }
    }
    encoded
}

/// Loads trending items for an empty query, or search results otherwise.
pub fn browse(
    key: &str,
    customer: &str,
    locale: &str,
    query: &str,
    stickers: bool,
    page: u32,
) -> Result<Page, Error> {
    if !valid_key(key) {
        return Err(Error::Key);
    }
    let kind = if stickers { "stickers" } else { "gifs" };
    let action = if query.is_empty() {
        "trending"
    } else {
        "search"
    };
    let mut url = format!(
        "https://api.klipy.com/api/v1/{key}/{kind}/{action}?page={page}&per_page=12&content_filter=high&customer_id={}&locale={}",
        encode(customer),
        encode(locale.split('-').next().unwrap_or("en"))
    );
    if !query.is_empty() {
        url.push_str("&q=");
        url.push_str(&encode(query));
    }
    let json: Value =
        serde_json::from_slice(&get(&url, 2 * 1024 * 1024)?).map_err(|_| Error::Unavailable)?;
    parse(&json)
}

fn parse(json: &Value) -> Result<Page, Error> {
    let data = &json["data"];
    let rows = data["data"].as_array().ok_or(Error::Unavailable)?;
    let items = rows
        .iter()
        .filter_map(|row| {
            let file = &row["file"];
            let gif = ["md", "hd", "sm", "xs"]
                .into_iter()
                .find_map(|size| file[size]["gif"]["url"].as_str().filter(|url| cdn(url)))?;
            let poster = ["xs", "sm", "md", "hd"].into_iter().find_map(|size| {
                ["jpg", "png", "webp", "gif"]
                    .into_iter()
                    .find_map(|format| file[size][format]["url"].as_str().filter(|url| cdn(url)))
            });
            Some(Item {
                title: row["title"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take(120)
                    .collect(),
                gif: gif.to_owned(),
                poster: poster.map(str::to_owned),
            })
        })
        .collect();
    Ok(Page {
        items,
        more: data["has_next"].as_bool().unwrap_or(false),
    })
}

/// Loads an optional thumbnail without credentials.
pub fn poster(url: &str) -> Option<Vec<u8>> {
    cdn(url).then(|| get(url, 4 * 1024 * 1024).ok()).flatten()
}

/// Downloads a GIF after checking its source, type and size.
pub fn gif_bytes(url: &str) -> Result<Vec<u8>, Error> {
    if !cdn(url) {
        return Err(Error::Unavailable);
    }
    let bytes = get(url, 20 * 1024 * 1024)?;
    if !bytes.starts_with(b"GIF89a") && !bytes.starts_with(b"GIF87a") {
        return Err(Error::Unavailable);
    }
    Ok(bytes)
}

/// Downloads and probes a GIF as a project asset.
pub fn download(url: &str, file: &Path) -> Result<crate::media::MediaSummary, Error> {
    let bytes = gif_bytes(url)?;
    let parent = file.parent().ok_or(Error::Unavailable)?;
    std::fs::create_dir_all(parent).map_err(|_| Error::Unavailable)?;
    if std::fs::write(file, bytes).is_err() {
        let _ = std::fs::remove_file(file);
        return Err(Error::Unavailable);
    }
    crate::media::probe(&file.to_string_lossy()).map_err(|_| {
        let _ = std::fs::remove_file(file);
        Error::Unavailable
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn reads_klipy_pages_and_only_uses_its_cdn() {
        let doc = json!({
            "result": true,
            "data": {
                "data": [
                    {"title": "Wave", "file": {
                        "sm": {
                            "gif": {"url": "https://static.klipy.com/ii/wave.gif"},
                            "jpg": {"url": "https://static.klipy.com/ii/wave.jpg"}
                        }
                    }},
                    {"title": "Sticker", "file": {
                        "sm": {"webp": {"url": "https://static.klipy.com/ii/sticker.webp"}},
                        "md": {"gif": {"url": "https://static.klipy.com/ii/sticker.gif"}}
                    }},
                    {"title": "Wrong host", "file": {"md": {
                        "gif": {"url": "https://static.klipy.com.example/ii/wave.gif"}
                    }}}
                ],
                "has_next": true
            }
        });
        let Ok(page) = super::parse(&doc) else {
            panic!("valid KLIPY page")
        };
        assert!(page.more);
        assert_eq!(page.items.len(), 2);
        assert_eq!(
            page.items[1].poster.as_deref(),
            Some("https://static.klipy.com/ii/sticker.webp")
        );
        assert_eq!(page.items[0].title, "Wave");
        assert_eq!(
            page.items[0].poster.as_deref(),
            Some("https://static.klipy.com/ii/wave.jpg")
        );
        assert_eq!(
            super::encode("مرحبا & GIF"),
            "%D9%85%D8%B1%D8%AD%D8%A8%D8%A7%20%26%20GIF"
        );
    }
}
