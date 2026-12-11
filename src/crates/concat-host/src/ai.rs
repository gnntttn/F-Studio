// SPDX-License-Identifier: AGPL-3.0-or-later

//! Image generation through Google AI Studio.

use std::io::Read;

use serde_json::{Value, json};

/// Request failures safe to display without disclosing credentials or prompts.
#[derive(Clone, Copy, Debug)]
pub enum Error {
    /// The model ID or key is invalid for this request.
    Invalid,
    /// The provider could not be reached.
    Network,
    /// The provider rejected the HTTP request.
    Status(u16),
    /// The response did not contain a usable image.
    Response,
}

/// Generate one still image using the user's Google AI Studio key.
pub fn generate_image(key: &str, model: &str, prompt: &str, ratio: &str) -> Result<Vec<u8>, Error> {
    use base64::Engine as _;

    if key.is_empty()
        || key.len() > 512
        || !key.bytes().all(|b| b.is_ascii_graphic())
        || model.is_empty()
        || model.len() > 128
        || !model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
        || prompt.is_empty()
        || prompt.len() > 16_000
        || !matches!(ratio, "1:1" | "9:16" | "16:9")
    {
        return Err(Error::Invalid);
    }

    let url =
        format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent");
    let body = json!({
        "contents": [{"role": "user", "parts": [{"text": prompt}]}],
        "generationConfig": {
            "responseModalities": ["IMAGE"],
            "imageConfig": {"aspectRatio": ratio}
        }
    });
    let response = crate::net::post_json(
        &url,
        &[("x-goog-api-key", key.to_owned())],
        &body.to_string(),
    )?;
    if !(200..300).contains(&response.status()) {
        return Err(Error::Status(response.status()));
    }
    const LIMIT: u64 = 32 * 1024 * 1024;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Network)?;
    if bytes.len() as u64 > LIMIT {
        return Err(Error::Response);
    }
    let reply: Value = serde_json::from_slice(&bytes).map_err(|_| Error::Response)?;
    let parts = reply
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .ok_or(Error::Response)?;
    let data = parts
        .iter()
        .filter_map(|part| part.get("inlineData"))
        .find_map(|inline| {
            let mime = inline["mimeType"].as_str()?;
            matches!(mime, "image/png" | "image/jpeg" | "image/webp")
                .then(|| inline["data"].as_str())
                .flatten()
        })
        .ok_or(Error::Response)?;
    base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| Error::Response)
}
