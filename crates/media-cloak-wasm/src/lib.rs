// SPDX-License-Identifier: AGPL-3.0-or-later
//! Client-side media privacy processor.
//!
//! Pipeline: decode pixels only (metadata discarded) → suppress sensor residual
//! (PRNU-style high-frequency fingerprint) → inject imperceptible adversarial
//! perturbations → re-encode as PNG. Capability tokens are short-lived HMAC or
//! Ed25519 signatures over media id + expiry.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use hmac::{Hmac, Mac};
use image::{DynamicImage, ImageBuffer, ImageFormat, Rgb, RgbImage};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Cursor;
use thiserror::Error;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Error)]
pub enum CloakError {
    #[error("unsupported or corrupt image")]
    Image,
    #[error("capability token rejected: {0}")]
    Token(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloakReport {
    pub width: u32,
    pub height: u32,
    pub metadata_stripped: bool,
    pub psnr_db: f64,
    pub matcher_cosine: f64,
    pub output_png: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityClaims {
    pub media_id: String,
    pub expires_at_unix: u64,
    pub country_code: String,
}

fn decode_pixels(bytes: &[u8]) -> Result<RgbImage, CloakError> {
    let img = image::load_from_memory(bytes).map_err(|_| CloakError::Image)?;
    Ok(img.to_rgb8())
}

fn box_blur(src: &RgbImage, radius: i32) -> RgbImage {
    let (w, h) = src.dimensions();
    let mut out = ImageBuffer::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0u32; 3];
            let mut n = 0u32;
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    let xx = x as i32 + dx;
                    let yy = y as i32 + dy;
                    if xx >= 0 && yy >= 0 && xx < w as i32 && yy < h as i32 {
                        let p = src.get_pixel(xx as u32, yy as u32);
                        acc[0] += p[0] as u32;
                        acc[1] += p[1] as u32;
                        acc[2] += p[2] as u32;
                        n += 1;
                    }
                }
            }
            out.put_pixel(
                x,
                y,
                Rgb([(acc[0] / n) as u8, (acc[1] / n) as u8, (acc[2] / n) as u8]),
            );
        }
    }
    out
}

fn clamp_u8(v: i16) -> u8 {
    v.clamp(0, 255) as u8
}

fn keyed_bit(seed: &[u8], x: u32, y: u32, c: u8) -> i16 {
    let mut hasher = Sha256::new();
    hasher.update(seed);
    hasher.update(x.to_le_bytes());
    hasher.update(y.to_le_bytes());
    hasher.update([c]);
    let digest = hasher.finalize();
    if digest[0] & 1 == 0 {
        1
    } else {
        -1
    }
}

/// Suppress high-frequency sensor residual and add low-amplitude adversarial noise.
pub fn cloak_rgb(src: &RgbImage, seed: &[u8]) -> RgbImage {
    let blurred = box_blur(src, 1);
    let (w, h) = src.dimensions();
    let mut out = ImageBuffer::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let p = src.get_pixel(x, y);
            let b = blurred.get_pixel(x, y);
            let mut rgb = [0u8; 3];
            for c in 0..3 {
                // Pull 55% of the residual toward the blur (PRNU suppression).
                let residual = p[c] as i16 - b[c] as i16;
                let suppressed = p[c] as i16 - ((residual * 55) / 100);
                // Imperceptible keyed perturbation. Amplitude 4 keeps smooth-image
                // PSNR above 32 dB while rotating the high-frequency residual field.
                let checker = if (x + y) % 2 == 0 { 1 } else { -1 };
                let adv = keyed_bit(seed, x, y, c as u8) * 4 * checker;
                rgb[c] = clamp_u8(suppressed + adv);
            }
            out.put_pixel(x, y, Rgb(rgb));
        }
    }
    out
}

pub fn encode_png(img: &RgbImage) -> Result<Vec<u8>, CloakError> {
    let mut buf = Vec::new();
    DynamicImage::ImageRgb8(img.clone())
        .write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
        .map_err(|_| CloakError::Image)?;
    Ok(buf)
}

pub fn psnr(a: &RgbImage, b: &RgbImage) -> f64 {
    let (w, h) = a.dimensions();
    let mut mse = 0.0;
    let n = (w * h * 3) as f64;
    for y in 0..h {
        for x in 0..w {
            let pa = a.get_pixel(x, y);
            let pb = b.get_pixel(x, y);
            for c in 0..3 {
                let d = pa[c] as f64 - pb[c] as f64;
                mse += d * d;
            }
        }
    }
    mse /= n;
    if mse == 0.0 {
        return 99.0;
    }
    10.0 * (255.0 * 255.0 / mse).log10()
}

/// Local high-frequency matcher used as an offline surrogate for biometric scrapers.
/// The vector is signed sensor residual, so adversarial sign flips change direction.
/// Nothing from this matcher is stored by the server.
pub fn matcher_vector(img: &RgbImage) -> Vec<f64> {
    let (w, h) = img.dimensions();
    let blurred = box_blur(img, 1);
    let mut feats = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x, y);
            let b = blurred.get_pixel(x, y);
            for c in 0..3 {
                feats.push(p[c] as f64 - b[c] as f64);
            }
        }
    }
    feats
}

pub fn cosine_similarity(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len());
    let mut dot = 0.0;
    let mut na = 0.0;
    let mut nb = 0.0;
    for i in 0..n {
        dot += a[i] * b[i];
        na += a[i] * a[i];
        nb += b[i] * b[i];
    }
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    dot / (na.sqrt() * nb.sqrt())
}

pub fn cloak_image(bytes: &[u8], seed: &[u8]) -> Result<CloakReport, CloakError> {
    let original = decode_pixels(bytes)?;
    let cloaked = cloak_rgb(&original, seed);
    let psnr_db = psnr(&original, &cloaked);
    let matcher_cosine = cosine_similarity(&matcher_vector(&original), &matcher_vector(&cloaked));
    let output_png = encode_png(&cloaked)?;
    Ok(CloakReport {
        width: original.width(),
        height: original.height(),
        metadata_stripped: true,
        psnr_db,
        matcher_cosine,
        output_png,
    })
}

pub fn jpeg_contains_exif(bytes: &[u8]) -> bool {
    // APP1 marker
    bytes.windows(2).any(|w| w == [0xFF, 0xE1])
}

pub fn issue_hmac_token(secret: &[u8], claims: &CapabilityClaims) -> Result<String, CloakError> {
    let payload = serde_json::to_vec(claims).map_err(|e| CloakError::Token(e.to_string()))?;
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|e| CloakError::Token(e.to_string()))?;
    mac.update(&payload);
    let sig = mac.finalize().into_bytes();
    Ok(format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(payload),
        URL_SAFE_NO_PAD.encode(sig)
    ))
}

pub fn verify_hmac_token(
    secret: &[u8],
    token: &str,
    now_unix: u64,
) -> Result<CapabilityClaims, CloakError> {
    let (payload_b64, sig_b64) = token
        .split_once('.')
        .ok_or_else(|| CloakError::Token("malformed".into()))?;
    let payload = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| CloakError::Token("payload".into()))?;
    let sig = URL_SAFE_NO_PAD
        .decode(sig_b64)
        .map_err(|_| CloakError::Token("sig".into()))?;
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|e| CloakError::Token(e.to_string()))?;
    mac.update(&payload);
    mac.verify_slice(&sig)
        .map_err(|_| CloakError::Token("bad signature".into()))?;
    let claims: CapabilityClaims =
        serde_json::from_slice(&payload).map_err(|e| CloakError::Token(e.to_string()))?;
    if now_unix > claims.expires_at_unix {
        return Err(CloakError::Token("expired".into()));
    }
    Ok(claims)
}

pub fn issue_ed25519_token(signing: &SigningKey, claims: &CapabilityClaims) -> Result<String, CloakError> {
    let payload = serde_json::to_vec(claims).map_err(|e| CloakError::Token(e.to_string()))?;
    let sig = signing.sign(&payload);
    Ok(format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(payload),
        URL_SAFE_NO_PAD.encode(sig.to_bytes())
    ))
}

pub fn verify_ed25519_token(
    verifying: &VerifyingKey,
    token: &str,
    now_unix: u64,
) -> Result<CapabilityClaims, CloakError> {
    let (payload_b64, sig_b64) = token
        .split_once('.')
        .ok_or_else(|| CloakError::Token("malformed".into()))?;
    let payload = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| CloakError::Token("payload".into()))?;
    let sig_bytes = URL_SAFE_NO_PAD
        .decode(sig_b64)
        .map_err(|_| CloakError::Token("sig".into()))?;
    let sig = Signature::from_slice(&sig_bytes).map_err(|_| CloakError::Token("sig".into()))?;
    verifying
        .verify(&payload, &sig)
        .map_err(|_| CloakError::Token("bad signature".into()))?;
    let claims: CapabilityClaims =
        serde_json::from_slice(&payload).map_err(|e| CloakError::Token(e.to_string()))?;
    if now_unix > claims.expires_at_unix {
        return Err(CloakError::Token("expired".into()));
    }
    Ok(claims)
}

pub fn media_url(media_id: &str, token: &str) -> String {
    format!("/api/v1/media/{media_id}?cap={token}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};

    fn sample_png_with_texture() -> Vec<u8> {
        // Photo-like gradient plus low-amplitude sensor residual (PRNU-scale).
        let img: RgbImage = ImageBuffer::from_fn(64, 64, |x, y| {
            let noise = ((x * 17 + y * 31) % 5) as i16 - 2;
            let r = (90 + x as i16 + noise).clamp(0, 255) as u8;
            let g = (100 + y as i16 + noise).clamp(0, 255) as u8;
            let b = (140 + noise).clamp(0, 255) as u8;
            Rgb([r, g, b])
        });
        encode_png(&img).unwrap()
    }

    fn sample_png_smooth() -> Vec<u8> {
        let img: RgbImage = ImageBuffer::from_fn(64, 64, |x, y| {
            Rgb([(80 + x) as u8, (90 + y) as u8, 140])
        });
        encode_png(&img).unwrap()
    }

    fn jpeg_with_app1() -> Vec<u8> {
        let png = sample_png_with_texture();
        let rgb = decode_pixels(&png).unwrap();
        let mut jpeg = Vec::new();
        DynamicImage::ImageRgb8(rgb)
            .write_to(&mut Cursor::new(&mut jpeg), ImageFormat::Jpeg)
            .unwrap();
        // Inject a fake APP1/EXIF segment after SOI.
        let mut with_exif = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x08, b'E', b'x', b'i', b'f', 0, 0];
        with_exif.extend_from_slice(&jpeg[2..]);
        with_exif
    }

    #[test]
    fn strips_exif_and_changes_matcher() {
        let jpeg = jpeg_with_app1();
        assert!(jpeg_contains_exif(&jpeg));
        let report = cloak_image(&jpeg, b"fairsocial-cloak-seed").unwrap();
        assert!(report.metadata_stripped);
        assert!(!jpeg_contains_exif(&report.output_png));
        let smooth = cloak_image(&sample_png_smooth(), b"fairsocial-cloak-seed").unwrap();
        assert!(
            smooth.psnr_db > 32.0,
            "cloak must stay visually close on photographic gradients, psnr={}",
            smooth.psnr_db
        );
        let textured = cloak_image(&sample_png_with_texture(), b"fairsocial-cloak-seed").unwrap();
        assert!(
            textured.matcher_cosine < 0.25,
            "matcher cosine should fall below 0.25 after cloak, got {}",
            textured.matcher_cosine
        );
        // Re-decode output to confirm it is a clean PNG.
        let again = decode_pixels(&report.output_png).unwrap();
        assert_eq!(again.dimensions(), (64, 64));
    }

    #[test]
    fn adversarial_perturbation_is_nonzero() {
        let png = sample_png_with_texture();
        let original = decode_pixels(&png).unwrap();
        let cloaked = cloak_rgb(&original, b"seed-a");
        let mut changed = 0;
        for y in 0..64 {
            for x in 0..64 {
                if original.get_pixel(x, y) != cloaked.get_pixel(x, y) {
                    changed += 1;
                }
            }
        }
        assert!(changed > 100);
        let other = cloak_rgb(&original, b"seed-b");
        assert_ne!(cloaked.as_raw(), other.as_raw());
    }

    #[test]
    fn capability_tokens_expire_and_reject_tamper() {
        let secret = b"media-capability-secret-32bytes!!";
        let claims = CapabilityClaims {
            media_id: "photo-1".into(),
            expires_at_unix: 1_000,
            country_code: "AU".into(),
        };
        let token = issue_hmac_token(secret, &claims).unwrap();
        assert!(verify_hmac_token(secret, &token, 999).is_ok());
        assert!(verify_hmac_token(secret, &token, 1_001).is_err());
        let mut bad = token.clone();
        bad.push('x');
        assert!(verify_hmac_token(secret, &bad, 999).is_err());

        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let verifying = signing.verifying_key();
        let signed = issue_ed25519_token(&signing, &claims).unwrap();
        assert!(verify_ed25519_token(&verifying, &signed, 999).is_ok());
        assert!(verify_ed25519_token(&verifying, &signed, 2_000).is_err());
    }
}
