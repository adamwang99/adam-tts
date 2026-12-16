//! The picture of each voice: one drawn for the app, or the user's own, already
//! cropped and compressed by the window.

use std::collections::BTreeMap;

use anyhow::{bail, Result};

/// By voice. A voice that is absent shows the app's own choice for it.
pub type Avatars = BTreeMap<String, String>;

const PHOTO: &str = "data:image/webp;base64,";
/// A 256 px picture needs far less; anything larger was not made by the app.
const MAX_PHOTO_CHARS: usize = 120_000;

/// `f07` and `m12` are drawings, anything else must be a small WebP picture.
pub fn check(picture: &str) -> Result<()> {
    if let Some(data) = picture.strip_prefix(PHOTO) {
        let base64 = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=');
        // "RIFF", the start of every WebP file.
        if picture.len() <= MAX_PHOTO_CHARS && data.starts_with("UklGR") && data.bytes().all(base64) {
            return Ok(());
        }
    } else if let [b'f' | b'm', tens, ones] = picture.as_bytes() {
        if tens.is_ascii_digit() && ones.is_ascii_digit() {
            return Ok(());
        }
    }
    bail!("BAD_PICTURE");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_drawings_and_small_webp_pictures_are_kept() {
        assert!(check("f07").is_ok());
        assert!(check(&format!("{PHOTO}UklGRhYAAABXRUJQ")).is_ok());
        let big = format!("{PHOTO}UklGR{}", "A".repeat(MAX_PHOTO_CHARS));
        for bad in ["", "x07", "../a", "data:image/svg+xml;base64,PHN2Zz4=", "data:image/webp;base64,UklGR\"><script>", "http://a/b.webp", &big] {
            assert!(check(bad).is_err(), "{}", &bad[..bad.len().min(40)]);
        }
    }
}
