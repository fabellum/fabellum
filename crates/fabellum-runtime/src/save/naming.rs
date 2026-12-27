// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Slot names as filenames.
//!
//! A slot name becomes a filename-safe stem under `saves/`: every character
//! outside `[A-Za-z0-9_-]` is percent-encoded as its UTF-8 bytes (`%D0%...`),
//! which keeps the mapping one-to-one — «да» and «ок» no longer collapse into
//! one file. Saves written before the encoding existed live under the old
//! underscore-sanitized names; reads fall back to those so old saves keep
//! loading.

use std::path::PathBuf;

/// `saves/<slot>.json` under the working directory.
pub(super) fn slot_path(slot: &str) -> PathBuf {
    PathBuf::from("saves").join(format!("{}.json", encode(slot)))
}

/// `saves/<slot>.png` under the working directory: the save's thumbnail.
pub(super) fn thumbnail_path(slot: &str) -> PathBuf {
    PathBuf::from("saves").join(format!("{}.png", encode(slot)))
}

/// The thumbnail of a slot already stored under `stem` on disk.
pub(super) fn thumbnail_for_stem(stem: &str) -> PathBuf {
    PathBuf::from("saves").join(format!("{stem}.png"))
}

/// The JSON file a read of `slot` resolves to: the encoded name when it
/// exists, else the legacy underscore-sanitized name, else the encoded one
/// (so a missing save reports the name it will write under).
pub(super) fn read_path(slot: &str) -> PathBuf {
    let path = slot_path(slot);
    if path.exists() {
        return path;
    }
    let legacy = PathBuf::from("saves").join(format!("{}.json", legacy_name(slot)));
    if legacy.exists() {
        return legacy;
    }
    path
}

/// Reverses [`encode`]: `%XX` becomes the byte it names; anything else stays.
/// A `%` not followed by two hex digits is kept literally.
pub(super) fn decode(stem: &str) -> String {
    let bytes = stem.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h = bytes[i + 1];
            let l = bytes[i + 2];
            if h.is_ascii_hexdigit() && l.is_ascii_hexdigit() {
                let hi = char::from(h).to_digit(16).expect("hex digit");
                let lo = char::from(l).to_digit(16).expect("hex digit");
                // Both digits are ≤ 15, so the value fits a u8.
                out.push(u8::try_from(hi * 16 + lo).expect("two hex digits"));
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Encodes a slot name as a filename-safe stem: characters outside
/// `[A-Za-z0-9_-]` become `%XX` of their UTF-8 bytes.
fn encode(slot: &str) -> String {
    let mut out = String::with_capacity(slot.len());
    for byte in slot.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' => {
                out.push(*byte as char);
            }
            _ => {
                out.push('%');
                out.push(char::from(b"0123456789ABCDEF"[(byte >> 4) as usize]));
                out.push(char::from(b"0123456789ABCDEF"[(byte & 15) as usize]));
            }
        }
    }
    out
}

/// Maps a slot name to the old underscore-sanitized stem: anything outside
/// `[A-Za-z0-9_-]` becomes `_`. Only reads fall back to these names.
fn legacy_name(slot: &str) -> String {
    slot.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{decode, encode};

    #[test]
    fn distinct_names_encode_to_distinct_stems() {
        assert_ne!(encode("да"), encode("ок"));
        assert_eq!(encode("да"), "%D0%B4%D0%B0");
        assert_eq!(encode("a-1_b"), "a-1_b");
        assert_eq!(encode("%"), "%25");
    }

    #[test]
    fn decoding_reverses_encoding() {
        for name in ["да", "ок", "a/b:c", "100%", "éè", "a-1_b", "%D0"] {
            assert_eq!(decode(&encode(name)), name, "round trip of {name}");
        }
    }

    #[test]
    fn legacy_stems_decode_to_themselves() {
        assert_eq!(decode("unit_old_slot"), "unit_old_slot");
        assert_eq!(decode("100%"), "100%");
    }
}
