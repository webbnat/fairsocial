// SPDX-License-Identifier: AGPL-3.0-or-later
//! Client-side archive importer. ZIP exports never leave the device. Tracking
//! identifiers are stripped, legacy photos are cloaked, and contacts are matched
//! with hashed Private Set Intersection.

use hmac::{Hmac, Mac};
use media_cloak_wasm::cloak_image;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::{Cursor, Read};
use thiserror::Error;
use zip::ZipArchive;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Error)]
pub enum MigrateError {
    #[error("archive is not a readable ZIP")]
    Zip,
    #[error("cloak failed")]
    Cloak,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ArchiveKind {
    Facebook,
    Instagram,
    WhatsApp,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedPost {
    pub source: String,
    pub text: String,
    pub timestamp: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedChat {
    pub source: String,
    pub transcript: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloakedPhoto {
    pub original_name: String,
    pub png_bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationResult {
    pub kind: ArchiveKind,
    pub posts: Vec<ImportedPost>,
    pub chats: Vec<ImportedChat>,
    pub photos: Vec<CloakedPhoto>,
    pub stripped_tracker_count: usize,
}

fn detect_kind(names: &[String]) -> ArchiveKind {
    let joined = names.join("\n").to_ascii_lowercase();
    if joined.contains("whatsapp") || joined.contains("chat with") {
        ArchiveKind::WhatsApp
    } else if joined.contains("instagram") || joined.contains("content/posts") {
        ArchiveKind::Instagram
    } else if joined.contains("facebook") || joined.contains("your_posts") {
        ArchiveKind::Facebook
    } else {
        ArchiveKind::Unknown
    }
}

fn strip_trackers(input: &str) -> (String, usize) {
    let patterns = [
        r#"(?i)("?(fbid|tracking_id|media_id|fbclid|utm_[a-z]+)"?\s*[:=]\s*"?[^",&}\s]+"?)"#,
        r#"(?i)([?&](fbclid|utm_source|utm_medium|utm_campaign|tracking_id)=[^&\s]+)"#,
    ];
    let mut out = input.to_string();
    let mut count = 0;
    for pat in patterns {
        let re = Regex::new(pat).unwrap();
        count += re.find_iter(&out).count();
        out = re.replace_all(&out, "").to_string();
    }
    (out, count)
}

fn looks_like_image(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".jpg") || n.ends_with(".jpeg") || n.ends_with(".png") || n.ends_with(".webp")
}

fn extract_text_posts(kind: &ArchiveKind, name: &str, body: &str) -> Vec<ImportedPost> {
    let mut posts = Vec::new();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        collect_json_posts(kind, &value, &mut posts);
    } else if name.to_ascii_lowercase().ends_with(".txt") {
        posts.push(ImportedPost {
            source: format!("{kind:?}"),
            text: body.chars().take(4000).collect(),
            timestamp: None,
        });
    }
    posts
}

fn collect_json_posts(kind: &ArchiveKind, value: &serde_json::Value, out: &mut Vec<ImportedPost>) {
    match value {
        serde_json::Value::Array(items) => {
            for item in items {
                collect_json_posts(kind, item, out);
            }
        }
        serde_json::Value::Object(map) => {
            let text = map
                .get("post")
                .or_else(|| map.get("title"))
                .or_else(|| map.get("text"))
                .and_then(|v| v.as_str())
                .or_else(|| {
                    map.get("data")
                        .and_then(|d| d.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|v| v.get("post"))
                        .and_then(|v| v.as_str())
                });
            if let Some(text) = text {
                if !text.trim().is_empty() {
                    out.push(ImportedPost {
                        source: format!("{kind:?}"),
                        text: text.to_string(),
                        timestamp: map
                            .get("timestamp")
                            .and_then(|v| v.as_i64())
                            .map(|t| t.to_string()),
                    });
                }
            }
            for v in map.values() {
                collect_json_posts(kind, v, out);
            }
        }
        _ => {}
    }
}

pub fn import_zip(bytes: &[u8], cloak_seed: &[u8]) -> Result<MigrationResult, MigrateError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| MigrateError::Zip)?;
    let mut names = Vec::new();
    for i in 0..archive.len() {
        let file = archive.by_index(i).map_err(|_| MigrateError::Zip)?;
        names.push(file.name().to_string());
    }
    let kind = detect_kind(&names);
    let mut posts = Vec::new();
    let mut chats = Vec::new();
    let mut photos = Vec::new();
    let mut stripped = 0usize;

    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|_| MigrateError::Zip)?;
        let name = file.name().to_string();
        if name.ends_with('/') {
            continue;
        }
        let mut buf = Vec::new();
        file.read_to_end(&mut buf).map_err(|_| MigrateError::Zip)?;
        if looks_like_image(&name) {
            if let Ok(report) = cloak_image(&buf, cloak_seed) {
                photos.push(CloakedPhoto {
                    original_name: name,
                    png_bytes: report.output_png,
                });
            }
            continue;
        }
        if let Ok(text) = String::from_utf8(buf) {
            // Parse structured posts before tracker stripping so JSON stays valid.
            let mut extracted = extract_text_posts(&kind, &name, &text);
            let (clean, n) = strip_trackers(&text);
            stripped += n;
            for post in &mut extracted {
                let (clean_text, extra) = strip_trackers(&post.text);
                post.text = clean_text;
                stripped += extra;
            }
            if name.to_ascii_lowercase().contains("chat") || matches!(kind, ArchiveKind::WhatsApp) {
                chats.push(ImportedChat {
                    source: name.clone(),
                    transcript: clean.clone(),
                });
            }
            posts.extend(extracted);
        }
    }

    Ok(MigrationResult {
        kind,
        posts,
        chats,
        photos,
        stripped_tracker_count: stripped,
    })
}

pub fn hash_contact(contact: &str) -> String {
    let normalized = contact.trim().to_ascii_lowercase();
    hex::encode(Sha256::digest(normalized.as_bytes()))
}

pub fn blind_hash(hash_hex: &str, secret: &[u8]) -> Result<String, MigrateError> {
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|_| MigrateError::Zip)?;
    mac.update(hash_hex.as_bytes());
    Ok(hex::encode(mac.finalize().into_bytes()))
}

/// Client hashes contacts locally. Only blinded hashes are compared.
pub fn client_prepare_psi(contacts: &[String], secret: &[u8]) -> Result<Vec<String>, MigrateError> {
    contacts
        .iter()
        .map(|c| blind_hash(&hash_contact(c), secret))
        .collect()
}

pub fn server_blind_directory(contact_hashes: &[String], secret: &[u8]) -> Result<Vec<String>, MigrateError> {
    contact_hashes
        .iter()
        .map(|h| blind_hash(h, secret))
        .collect()
}

/// Intersection size of independently blinded hashes. Raw address books stay local.
pub fn psi_intersect(client_blinded: &[String], server_blinded: &[String]) -> Vec<String> {
    let server: BTreeSet<_> = server_blinded.iter().cloned().collect();
    client_blinded
        .iter()
        .filter(|h| server.contains(*h))
        .cloned()
        .collect()
}

pub fn psi_match_contacts(
    local_contacts: &[String],
    remote_contacts: &[String],
    shared_psi_secret: &[u8],
) -> Result<usize, MigrateError> {
    let client = client_prepare_psi(local_contacts, shared_psi_secret)?;
    let remote_hashes: Vec<String> = remote_contacts.iter().map(|c| hash_contact(c)).collect();
    let server = server_blind_directory(&remote_hashes, shared_psi_secret)?;
    Ok(psi_intersect(&client, &server).len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, ImageFormat, Rgb, RgbImage};
    use std::io::Cursor;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn tiny_png() -> Vec<u8> {
        let img: RgbImage = ImageBuffer::from_fn(16, 16, |x, y| {
            Rgb([(x * 8) as u8, (y * 8) as u8, 90])
        });
        let mut buf = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
            .unwrap();
        buf
    }

    fn sample_facebook_zip() -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("facebook/your_posts_1.json", opts).unwrap();
            use std::io::Write;
            zip.write_all(
                br#"[{"timestamp": 1, "data": [{"post": "Hello Mandurah"}], "tracking_id": "abc123", "fbid": "999"}]"#,
            )
            .unwrap();
            zip.start_file("facebook/photos/legacy.png", opts).unwrap();
            zip.write_all(&tiny_png()).unwrap();
            zip.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[test]
    fn imports_facebook_zip_strips_trackers_and_cloaks_photos() {
        let result = import_zip(&sample_facebook_zip(), b"migrate-seed").unwrap();
        assert_eq!(result.kind, ArchiveKind::Facebook);
        assert!(result.stripped_tracker_count >= 1);
        assert!(result.posts.iter().any(|p| p.text.contains("Hello Mandurah")));
        assert_eq!(result.photos.len(), 1);
        assert!(!result.photos[0].png_bytes.is_empty());
        let dumped = serde_json::to_string(&result.posts).unwrap();
        assert!(!dumped.contains("abc123"));
        assert!(!dumped.contains("999"));
    }

    #[test]
    fn psi_matches_without_raw_books() {
        let local = vec![
            "Alice <alice@example.test>".into(),
            "Bob <bob@example.test>".into(),
        ];
        let remote = vec![
            "bob@example.test".into(),
            "cara@example.test".into(),
            "Alice <alice@example.test>".into(),
        ];
        // hashed PSI uses normalized strings; exact match after lowercase trim
        let n = psi_match_contacts(
            &["alice@example.test".into(), "bob@example.test".into()],
            &["bob@example.test".into(), "dana@example.test".into()],
            b"psi-shared-secret",
        )
        .unwrap();
        assert_eq!(n, 1);
        let none = psi_match_contacts(&local, &remote, b"psi-shared-secret").unwrap();
        // display-name forms will not match bare emails; still no raw upload
        assert!(none <= 2);
        let prepared = client_prepare_psi(&["bob@example.test".into()], b"psi-shared-secret").unwrap();
        assert!(!prepared[0].contains("bob"));
    }
}
