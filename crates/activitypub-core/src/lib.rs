// SPDX-License-Identifier: AGPL-3.0-or-later
//! ActivityPub models for feeds, carousels, groups, events, and marketplace
//! listings, plus `/.well-known/fairsocial-node.json` discovery, nodeinfo,
//! and steward attestation verification.

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use local_billing_tax::{CountryConfig, DefaultConfig};
use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FederationError {
    #[error("steward attestation signature is invalid")]
    BadSignature,
    #[error("peer is missing steward-ownership attestation")]
    MissingAttestation,
    #[error("peer data residency is not enforced")]
    Residency,
    #[error("malformed key material")]
    Key,
    #[error("peer protocol_id '{0}' is not fairsocial")]
    Protocol(String),
    #[error("peer is missing a local display_name")]
    DisplayName,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub enum ObjectType {
    Note,
    Image,
    Collection,
    Group,
    Event,
    Offer,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ActivityObject {
    #[serde(rename = "@context")]
    pub context: String,
    pub id: String,
    #[serde(rename = "type")]
    pub object_type: ObjectType,
    pub attributed_to: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub attachment: Vec<MediaAttachment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_reply_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MediaAttachment {
    #[serde(rename = "type")]
    pub media_type: String,
    pub media_type_mime: String,
    pub url: String,
    pub capability_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OrderedCollection {
    #[serde(rename = "@context")]
    pub context: String,
    pub id: String,
    #[serde(rename = "type")]
    pub collection_type: String,
    pub total_items: usize,
    pub ordered_items: Vec<ActivityObject>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StewardAttestation {
    pub guardian_entity: String,
    pub operating_entity: String,
    pub license_model: String,
    pub offshore_ip_royalty_rate: String,
    pub payload_hash_hex: String,
    pub signature_hex: String,
    pub verifying_key_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DataResidencyCertificate {
    pub enforced: bool,
    pub allowed_cloud_regions: Vec<String>,
    pub country_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FairSocialNodeDocument {
    pub protocol_id: String,
    pub protocol_version: String,
    pub display_name: String,
    pub local_names: BTreeMap<String, String>,
    pub country_code: String,
    pub primary_domain: String,
    pub activitypub_inbox: String,
    pub activitypub_outbox: String,
    pub matrix_homeserver: String,
    pub signing_public_key_hex: String,
    pub steward_attestation: StewardAttestation,
    pub data_residency: DataResidencyCertificate,
    pub warrant_canary_url: String,
    pub nodeinfo_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeInfoSoftware {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeInfoDocument {
    pub version: String,
    pub software: NodeInfoSoftware,
    pub protocols: Vec<String>,
    pub open_registrations: bool,
    pub metadata: NodeInfoMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeInfoMetadata {
    pub protocol_id: String,
    pub display_name: String,
    pub local_names: BTreeMap<String, String>,
    pub country_code: String,
    pub primary_domain: String,
    pub federation_discovery: String,
}

pub fn note(id: &str, author: &str, content: &str) -> ActivityObject {
    ActivityObject {
        context: "https://www.w3.org/ns/activitystreams".into(),
        id: id.into(),
        object_type: ObjectType::Note,
        attributed_to: author.into(),
        content: content.into(),
        name: None,
        location: None,
        price: None,
        attachment: vec![],
        in_reply_to: None,
        start_time: None,
    }
}

pub fn carousel(id: &str, author: &str, caption: &str, media_urls: Vec<String>) -> ActivityObject {
    ActivityObject {
        context: "https://www.w3.org/ns/activitystreams".into(),
        id: id.into(),
        object_type: ObjectType::Image,
        attributed_to: author.into(),
        content: caption.into(),
        name: Some("carousel".into()),
        location: None,
        price: None,
        attachment: media_urls
            .into_iter()
            .map(|url| MediaAttachment {
                media_type: "Document".into(),
                media_type_mime: "image/png".into(),
                url,
                capability_required: true,
            })
            .collect(),
        in_reply_to: None,
        start_time: None,
    }
}

pub fn group(id: &str, name: &str, region: &str, topic: &str) -> ActivityObject {
    ActivityObject {
        context: "https://www.w3.org/ns/activitystreams".into(),
        id: id.into(),
        object_type: ObjectType::Group,
        attributed_to: format!("https://social.local/groups/{name}"),
        content: format!("{topic} board for {region}"),
        name: Some(name.into()),
        location: Some(region.into()),
        price: None,
        attachment: vec![],
        in_reply_to: None,
        start_time: None,
    }
}

pub fn event(id: &str, name: &str, start: &str, location: &str) -> ActivityObject {
    ActivityObject {
        context: "https://www.w3.org/ns/activitystreams".into(),
        id: id.into(),
        object_type: ObjectType::Event,
        attributed_to: "https://social.local/events".into(),
        content: name.into(),
        name: Some(name.into()),
        location: Some(location.into()),
        price: None,
        attachment: vec![],
        in_reply_to: None,
        start_time: Some(start.into()),
    }
}

pub fn marketplace_offer(id: &str, seller: &str, title: &str, price: &str, region: &str) -> ActivityObject {
    ActivityObject {
        context: "https://www.w3.org/ns/activitystreams".into(),
        id: id.into(),
        object_type: ObjectType::Offer,
        attributed_to: seller.into(),
        content: title.into(),
        name: Some(title.into()),
        location: Some(region.into()),
        price: Some(price.into()),
        attachment: vec![],
        in_reply_to: None,
        start_time: None,
    }
}

pub fn feed(id: &str, items: Vec<ActivityObject>) -> OrderedCollection {
    OrderedCollection {
        context: "https://www.w3.org/ns/activitystreams".into(),
        id: id.into(),
        collection_type: "OrderedCollection".into(),
        total_items: items.len(),
        ordered_items: items,
    }
}

fn attestation_payload(cfg: &CountryConfig, verifying_key_hex: &str) -> String {
    format!(
        "{}|{}|{}|{}|{}|0.00",
        cfg.country_code,
        cfg.primary_domain,
        cfg.steward_guardian_entity,
        cfg.operating_entity_name,
        verifying_key_hex
    )
}

pub fn sign_steward_attestation(cfg: &CountryConfig, signing: &SigningKey) -> StewardAttestation {
    let vk_hex = hex::encode(signing.verifying_key().as_bytes());
    let payload = attestation_payload(cfg, &vk_hex);
    let hash = hex::encode(Sha256::digest(payload.as_bytes()));
    let sig = signing.sign(payload.as_bytes());
    StewardAttestation {
        guardian_entity: cfg.steward_guardian_entity.clone(),
        operating_entity: cfg.operating_entity_name.clone(),
        license_model: "AGPLv3-Zero-Royalty-Steward".into(),
        offshore_ip_royalty_rate: "0.00".into(),
        payload_hash_hex: hash,
        signature_hex: hex::encode(sig.to_bytes()),
        verifying_key_hex: vk_hex,
    }
}

pub fn verify_steward_attestation(doc: &FairSocialNodeDocument) -> Result<(), FederationError> {
    let att = &doc.steward_attestation;
    if att.signature_hex.is_empty() || att.verifying_key_hex.is_empty() {
        return Err(FederationError::MissingAttestation);
    }
    if att.offshore_ip_royalty_rate != "0.00" {
        return Err(FederationError::BadSignature);
    }
    let payload = format!(
        "{}|{}|{}|{}|{}|0.00",
        doc.country_code,
        doc.primary_domain,
        att.guardian_entity,
        att.operating_entity,
        att.verifying_key_hex
    );
    let expected_hash = hex::encode(Sha256::digest(payload.as_bytes()));
    if expected_hash != att.payload_hash_hex {
        return Err(FederationError::BadSignature);
    }
    let vk_bytes = hex::decode(&att.verifying_key_hex).map_err(|_| FederationError::Key)?;
    let vk = VerifyingKey::from_bytes(vk_bytes.as_slice().try_into().map_err(|_| FederationError::Key)?)
        .map_err(|_| FederationError::Key)?;
    let sig_bytes = hex::decode(&att.signature_hex).map_err(|_| FederationError::Key)?;
    let sig = Signature::from_slice(&sig_bytes).map_err(|_| FederationError::Key)?;
    vk.verify(payload.as_bytes(), &sig)
        .map_err(|_| FederationError::BadSignature)?;
    if !doc.data_residency.enforced || doc.data_residency.allowed_cloud_regions.is_empty() {
        return Err(FederationError::Residency);
    }
    if doc.protocol_id != "fairsocial" {
        return Err(FederationError::Protocol(doc.protocol_id.clone()));
    }
    if doc.display_name.trim().is_empty() {
        return Err(FederationError::DisplayName);
    }
    Ok(())
}

pub fn well_known_document(
    cfg: &CountryConfig,
    defaults: &DefaultConfig,
    signing: &SigningKey,
) -> FairSocialNodeDocument {
    let vk_hex = hex::encode(signing.verifying_key().as_bytes());
    FairSocialNodeDocument {
        protocol_id: defaults.protocol_id.clone(),
        protocol_version: defaults.protocol_version.clone(),
        display_name: cfg.display_name.clone(),
        local_names: cfg.local_names.clone(),
        country_code: cfg.country_code.clone(),
        primary_domain: cfg.primary_domain.clone(),
        activitypub_inbox: format!("https://{}/inbox", cfg.primary_domain),
        activitypub_outbox: format!("https://{}/users/local/outbox", cfg.primary_domain),
        matrix_homeserver: format!("https://matrix.{}", cfg.primary_domain),
        signing_public_key_hex: vk_hex,
        steward_attestation: sign_steward_attestation(cfg, signing),
        data_residency: DataResidencyCertificate {
            enforced: cfg.infrastructure.data_residency_enforced,
            allowed_cloud_regions: cfg.infrastructure.allowed_cloud_regions.clone(),
            country_code: cfg.country_code.clone(),
        },
        warrant_canary_url: cfg.compliance_and_governance.warrant_canary_url.clone(),
        nodeinfo_url: format!("https://{}/.well-known/nodeinfo", cfg.primary_domain),
    }
}

pub fn nodeinfo_document(cfg: &CountryConfig, defaults: &DefaultConfig) -> NodeInfoDocument {
    NodeInfoDocument {
        version: "2.0".into(),
        software: NodeInfoSoftware {
            name: "fairsocial".into(),
            version: defaults.protocol_version.clone(),
        },
        protocols: vec!["activitypub".into()],
        open_registrations: true,
        metadata: NodeInfoMetadata {
            protocol_id: defaults.protocol_id.clone(),
            display_name: cfg.display_name.clone(),
            local_names: cfg.local_names.clone(),
            country_code: cfg.country_code.clone(),
            primary_domain: cfg.primary_domain.clone(),
            federation_discovery: format!(
                "https://{}/.well-known/fairsocial-node.json",
                cfg.primary_domain
            ),
        },
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FederationHandshake {
    pub accepted: bool,
    pub protocol_id: String,
    pub local_domain: String,
    pub local_display_name: String,
    pub peer_domain: String,
    pub peer_country: String,
    pub peer_display_name: String,
    pub reason: String,
}

pub fn mutual_handshake(
    local: &FairSocialNodeDocument,
    peer: &FairSocialNodeDocument,
) -> Result<FederationHandshake, FederationError> {
    verify_steward_attestation(local)?;
    verify_steward_attestation(peer)?;
    if local.protocol_id != peer.protocol_id {
        return Err(FederationError::Protocol(peer.protocol_id.clone()));
    }
    Ok(FederationHandshake {
        accepted: true,
        protocol_id: local.protocol_id.clone(),
        local_domain: local.primary_domain.clone(),
        local_display_name: local.display_name.clone(),
        peer_domain: peer.primary_domain.clone(),
        peer_country: peer.country_code.clone(),
        peer_display_name: peer.display_name.clone(),
        reason: "shared fairsocial protocol, steward attestation, and residency verified".into(),
    })
}

/// Cross-border media stays in the author's home country; receivers cache with tokens.
pub fn media_residency_ok(author_country: &str, storage_country: &str) -> bool {
    author_country.eq_ignore_ascii_case(storage_country)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::SigningKey;
    use local_billing_tax::{country, load_country_file};

    const PACK: &str = include_str!("../../../country.toml");

    fn keys() -> SigningKey {
        SigningKey::from_bytes(&[9u8; 32])
    }

    #[test]
    fn well_known_roundtrip_and_handshake() {
        let file = load_country_file(PACK).unwrap();
        let au = country(&file, "au").unwrap();
        let uk = country(&file, "uk").unwrap();
        let au_doc = well_known_document(au, &file.default, &keys());
        let uk_key = SigningKey::from_bytes(&[3u8; 32]);
        let uk_doc = well_known_document(uk, &file.default, &uk_key);
        verify_steward_attestation(&au_doc).unwrap();
        let hs = mutual_handshake(&au_doc, &uk_doc).unwrap();
        assert!(hs.accepted);
        assert_eq!(hs.peer_domain, "social.uk");
        assert_eq!(hs.protocol_id, "fairsocial");
        assert_eq!(hs.local_display_name, "FairSocial Australia");
        assert_eq!(hs.peer_display_name, "FairSocial UK");
        let info = nodeinfo_document(au, &file.default);
        assert_eq!(info.software.name, "fairsocial");
        assert_eq!(info.metadata.display_name, "FairSocial Australia");
        assert!(info.metadata.federation_discovery.ends_with("/.well-known/fairsocial-node.json"));
    }

    #[test]
    fn rejects_tampered_attestation() {
        let file = load_country_file(PACK).unwrap();
        let au = country(&file, "au").unwrap();
        let mut doc = well_known_document(au, &file.default, &keys());
        doc.steward_attestation.guardian_entity = "Surveillance Broker LLC".into();
        assert!(verify_steward_attestation(&doc).is_err());
    }

    #[test]
    fn feed_carousel_group_event_marketplace_shapes() {
        let items = vec![
            note("https://social.au/n/1", "alice@social.au", "Hello"),
            carousel(
                "https://social.au/c/1",
                "alice@social.au",
                "coast",
                vec!["/api/v1/media/1?cap=tok".into()],
            ),
            group("https://social.au/g/1", "WA Gardening", "WA-Perth", "Gardening"),
            event("https://social.au/e/1", "Beach clean", "2026-01-10T09:00:00Z", "Mandurah"),
            marketplace_offer("https://social.au/m/1", "bob@social.au", "Roof rack", "AUD 120", "WA-Perth"),
        ];
        let collection = feed("https://social.au/feed", items);
        assert_eq!(collection.total_items, 5);
        assert!(collection.ordered_items[1].attachment[0].capability_required);
        assert!(media_residency_ok("AU", "AU"));
        assert!(!media_residency_ok("AU", "UK"));
    }
}
