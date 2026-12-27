// SPDX-License-Identifier: AGPL-3.0-or-later
//! Statutory-only safety controls. There are no corporate community guidelines.
//! Public-surface screening is local and uses no third-party moderation APIs.
//! E2EE chat stays ciphertext-only until a member files a franked report.

use hmac::{Hmac, Mac};
use local_billing_tax::LegalComplianceConfig;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use thiserror::Error;

type HmacSha256 = Hmac<Sha256>;

pub const VISIBILITY_PUBLIC: &str = "public";
pub const VISIBILITY_AUTHOR_ONLY: &str = "author_only";
pub const VISIBILITY_STATUTORY_REMOVED: &str = "statutory_removed";

#[derive(Debug, Error)]
pub enum SafetyError {
    #[error("franking verification failed")]
    Franking,
    #[error("unknown statutory category '{0}'")]
    UnknownCategory(String),
    #[error("decision is not permitted under statutory-only moderation")]
    Decision,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModerationDecision {
    Dismiss,
    RestrictPublicVisibility,
    StatutoryTakedown,
    SuspendRoomStatutory,
}

impl ModerationDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dismiss => "dismiss",
            Self::RestrictPublicVisibility => "restrict_public_visibility",
            Self::StatutoryTakedown => "statutory_takedown",
            Self::SuspendRoomStatutory => "suspend_room_statutory",
        }
    }

    pub fn parse(value: &str) -> Result<Self, SafetyError> {
        match value {
            "dismiss" => Ok(Self::Dismiss),
            "restrict_public_visibility" => Ok(Self::RestrictPublicVisibility),
            "statutory_takedown" => Ok(Self::StatutoryTakedown),
            "suspend_room_statutory" => Ok(Self::SuspendRoomStatutory),
            _ => Err(SafetyError::Decision),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PublicSurfaceAction {
    Allow,
    RestrictPublicVisibility,
    StatutoryTakedown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScreeningResult {
    pub action: PublicSurfaceAction,
    pub category: Option<String>,
    pub statutory_basis: Option<String>,
    pub visibility: String,
}

#[derive(Debug, Clone)]
struct StatuteRule {
    category: &'static str,
    needles: &'static [&'static str],
    takedown: bool,
}

/// Local statutory-risk patterns. Markers keep tests deterministic without
/// embedding illegal sample material. CSAM screening uses category markers and
/// steward hash denylist hooks only.
const RULES: &[StatuteRule] = &[
    StatuteRule {
        category: "terrorism_extremism",
        needles: &[
            "fs_statute:terrorism_extremism",
            "recruiting for a terrorist organization",
            "join our terrorist organization",
        ],
        takedown: true,
    },
    StatuteRule {
        category: "csam_exploitation",
        needles: &["fs_statute:csam_exploitation"],
        takedown: true,
    },
    StatuteRule {
        category: "violent_threats",
        needles: &[
            "fs_statute:violent_threats",
            "i will kill you",
            "bomb threat against",
        ],
        takedown: true,
    },
    StatuteRule {
        category: "hate_speech_incitement",
        needles: &[
            "fs_statute:hate_speech_incitement",
            "incite hatred against a protected group",
        ],
        takedown: false,
    },
    StatuteRule {
        category: "fraud_scams",
        needles: &["fs_statute:fraud_scams", "send gift cards to claim this prize"],
        takedown: false,
    },
];

pub fn screen_public_surface(text: &str, legal: &LegalComplianceConfig) -> ScreeningResult {
    if !legal.public_surface_screening || !legal.statutory_only {
        return ScreeningResult {
            action: PublicSurfaceAction::Allow,
            category: None,
            statutory_basis: None,
            visibility: VISIBILITY_PUBLIC.into(),
        };
    }
    let haystack = text.to_ascii_lowercase();
    for rule in RULES {
        if !legal.legal_categories.iter().any(|c| c == rule.category) {
            continue;
        }
        if rule.needles.iter().any(|n| haystack.contains(n)) {
            let takedown = rule.takedown
                || legal
                    .statutory_takedown_categories
                    .iter()
                    .any(|c| c == rule.category);
            if takedown {
                return ScreeningResult {
                    action: PublicSurfaceAction::StatutoryTakedown,
                    category: Some(rule.category.into()),
                    statutory_basis: Some(legal.statutory_framework.clone()),
                    visibility: VISIBILITY_STATUTORY_REMOVED.into(),
                };
            }
            return ScreeningResult {
                action: PublicSurfaceAction::RestrictPublicVisibility,
                category: Some(rule.category.into()),
                statutory_basis: Some(legal.statutory_framework.clone()),
                visibility: VISIBILITY_AUTHOR_ONLY.into(),
            };
        }
    }
    ScreeningResult {
        action: PublicSurfaceAction::Allow,
        category: None,
        statutory_basis: None,
        visibility: VISIBILITY_PUBLIC.into(),
    }
}

pub fn generate_franking_key() -> [u8; 32] {
    let mut key = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut key);
    key
}

pub fn franking_metadata(room_id: &str, epoch: u64, nonce_hex: &str, ciphertext_hex: &str) -> String {
    format!("{room_id}|{epoch}|{nonce_hex}|{ciphertext_hex}")
}

pub fn compute_franking_tag(
    franking_key: &[u8],
    plaintext: &str,
    metadata: &str,
) -> Result<String, SafetyError> {
    let mut mac = HmacSha256::new_from_slice(franking_key).map_err(|_| SafetyError::Franking)?;
    mac.update(plaintext.as_bytes());
    mac.update(b"|");
    mac.update(metadata.as_bytes());
    Ok(hex::encode(mac.finalize().into_bytes()))
}

pub fn verify_franking_tag(
    franking_key: &[u8],
    plaintext: &str,
    metadata: &str,
    expected_tag_hex: &str,
) -> Result<(), SafetyError> {
    let actual = compute_franking_tag(franking_key, plaintext, metadata)?;
    if actual.eq_ignore_ascii_case(expected_tag_hex) {
        Ok(())
    } else {
        Err(SafetyError::Franking)
    }
}

pub fn visibility_after_decision(decision: ModerationDecision) -> &'static str {
    match decision {
        ModerationDecision::Dismiss => VISIBILITY_PUBLIC,
        ModerationDecision::RestrictPublicVisibility => VISIBILITY_AUTHOR_ONLY,
        ModerationDecision::StatutoryTakedown | ModerationDecision::SuspendRoomStatutory => {
            VISIBILITY_STATUTORY_REMOVED
        }
    }
}

pub fn category_requires_takedown(legal: &LegalComplianceConfig, category: &str) -> bool {
    legal
        .statutory_takedown_categories
        .iter()
        .any(|c| c == category)
}

#[cfg(test)]
mod tests {
    use super::*;
    use local_billing_tax::{country, load_country_file};

    const PACK: &str = include_str!("../../../country.toml");

    fn au_legal() -> LegalComplianceConfig {
        let file = load_country_file(PACK).unwrap();
        country(&file, "au").unwrap().legal_compliance.clone()
    }

    #[test]
    fn hate_incitement_restricts_public_visibility() {
        let result = screen_public_surface(
            "FS_STATUTE:hate_speech_incitement incite hatred against a protected group",
            &au_legal(),
        );
        assert_eq!(result.action, PublicSurfaceAction::RestrictPublicVisibility);
        assert_eq!(result.visibility, VISIBILITY_AUTHOR_ONLY);
        assert_eq!(result.category.as_deref(), Some("hate_speech_incitement"));
    }

    #[test]
    fn terrorism_requires_statutory_takedown() {
        let result = screen_public_surface(
            "FS_STATUTE:terrorism_extremism recruiting for a terrorist organization",
            &au_legal(),
        );
        assert_eq!(result.action, PublicSurfaceAction::StatutoryTakedown);
        assert_eq!(result.visibility, VISIBILITY_STATUTORY_REMOVED);
    }

    #[test]
    fn ordinary_listing_is_allowed() {
        let result = screen_public_surface("Roof rack in good condition", &au_legal());
        assert_eq!(result.action, PublicSurfaceAction::Allow);
        assert_eq!(result.visibility, VISIBILITY_PUBLIC);
    }

    #[test]
    fn franking_accepts_authentic_report_and_rejects_tamper() {
        let key = generate_franking_key();
        let metadata = franking_metadata("room-1", 2, "aa", "bbcc");
        let tag = compute_franking_tag(&key, "meet at the trailhead", &metadata).unwrap();
        verify_franking_tag(&key, "meet at the trailhead", &metadata, &tag).unwrap();
        assert!(verify_franking_tag(&key, "tampered plaintext", &metadata, &tag).is_err());
    }

    #[test]
    fn country_packs_are_statutory_only() {
        let file = load_country_file(PACK).unwrap();
        for code in ["au", "uk", "ca"] {
            let legal = &country(&file, code).unwrap().legal_compliance;
            assert!(legal.statutory_only);
            assert_eq!(legal.default_public_action, "restrict_public_visibility");
            assert!(legal.legal_categories.iter().any(|c| c == "csam_exploitation"));
        }
    }
}
