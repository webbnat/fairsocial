// SPDX-License-Identifier: AGPL-3.0-or-later
//! Zero-knowledge social graph: friend lists, group rosters, and private
//! metadata are encrypted on the client with XChaCha20-Poly1305. The server
//! stores only opaque ciphertext.

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zeroize::{Zeroize, ZeroizeOnDrop};

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 24;

#[derive(Debug, Error)]
pub enum GraphError {
    #[error("encryption failed")]
    Encrypt,
    #[error("decryption failed: ciphertext is truncated, tampered, or the key is wrong")]
    Decrypt,
    #[error("serialization failed: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("key must be 32 bytes")]
    KeyLength,
}

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct GraphKey(pub [u8; KEY_LEN]);

impl GraphKey {
    pub fn generate() -> Self {
        let mut key = [0u8; KEY_LEN];
        rand::thread_rng().fill_bytes(&mut key);
        Self(key)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, GraphError> {
        if bytes.len() != KEY_LEN {
            return Err(GraphError::KeyLength);
        }
        let mut key = [0u8; KEY_LEN];
        key.copy_from_slice(bytes);
        Ok(Self(key))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FriendList {
    pub owner_handle: String,
    pub friends: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GroupRoster {
    pub group_id: String,
    pub members: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrivateMetadata {
    pub owner_handle: String,
    pub display_name: String,
    pub bio: String,
    pub locale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EncryptedBlob {
    pub nonce_hex: String,
    pub ciphertext_hex: String,
    pub kind: String,
}

fn cipher(key: &GraphKey) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new((&key.0).into())
}

pub fn encrypt_bytes(key: &GraphKey, plaintext: &[u8], kind: &str) -> Result<EncryptedBlob, GraphError> {
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ciphertext = cipher(key)
        .encrypt(nonce, plaintext)
        .map_err(|_| GraphError::Encrypt)?;
    Ok(EncryptedBlob {
        nonce_hex: hex::encode(nonce_bytes),
        ciphertext_hex: hex::encode(ciphertext),
        kind: kind.to_string(),
    })
}

pub fn decrypt_bytes(key: &GraphKey, blob: &EncryptedBlob) -> Result<Vec<u8>, GraphError> {
    let nonce_bytes = hex::decode(&blob.nonce_hex).map_err(|_| GraphError::Decrypt)?;
    if nonce_bytes.len() != NONCE_LEN {
        return Err(GraphError::Decrypt);
    }
    let ciphertext = hex::decode(&blob.ciphertext_hex).map_err(|_| GraphError::Decrypt)?;
    let nonce = XNonce::from_slice(&nonce_bytes);
    cipher(key)
        .decrypt(nonce, ciphertext.as_ref())
        .map_err(|_| GraphError::Decrypt)
}

pub fn encrypt_friend_list(key: &GraphKey, list: &FriendList) -> Result<EncryptedBlob, GraphError> {
    encrypt_bytes(key, &serde_json::to_vec(list)?, "friend_list")
}

pub fn decrypt_friend_list(key: &GraphKey, blob: &EncryptedBlob) -> Result<FriendList, GraphError> {
    Ok(serde_json::from_slice(&decrypt_bytes(key, blob)?)?)
}

pub fn encrypt_group_roster(key: &GraphKey, roster: &GroupRoster) -> Result<EncryptedBlob, GraphError> {
    encrypt_bytes(key, &serde_json::to_vec(roster)?, "group_roster")
}

pub fn decrypt_group_roster(key: &GraphKey, blob: &EncryptedBlob) -> Result<GroupRoster, GraphError> {
    Ok(serde_json::from_slice(&decrypt_bytes(key, blob)?)?)
}

pub fn encrypt_private_metadata(
    key: &GraphKey,
    meta: &PrivateMetadata,
) -> Result<EncryptedBlob, GraphError> {
    encrypt_bytes(key, &serde_json::to_vec(meta)?, "private_metadata")
}

pub fn decrypt_private_metadata(
    key: &GraphKey,
    blob: &EncryptedBlob,
) -> Result<PrivateMetadata, GraphError> {
    Ok(serde_json::from_slice(&decrypt_bytes(key, blob)?)?)
}

/// Server-side view: only ciphertext, never plaintext graph material.
pub fn server_store_record(blob: &EncryptedBlob) -> serde_json::Value {
    serde_json::json!({
        "kind": blob.kind,
        "nonce_hex": blob.nonce_hex,
        "ciphertext_hex": blob.ciphertext_hex,
        "plaintext_present": false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friend_list_roundtrip_and_server_cannot_read() {
        let key = GraphKey::generate();
        let list = FriendList {
            owner_handle: "alice@social.au".into(),
            friends: vec!["bob@social.uk".into(), "cara@social.ca".into()],
        };
        let blob = encrypt_friend_list(&key, &list).unwrap();
        let stored = server_store_record(&blob);
        assert_eq!(stored["plaintext_present"], false);
        let dumped = stored.to_string();
        assert!(!dumped.contains("bob@social.uk"));
        assert!(!dumped.contains("cara@social.ca"));
        let opened = decrypt_friend_list(&key, &blob).unwrap();
        assert_eq!(opened, list);
    }

    #[test]
    fn wrong_key_fails() {
        let key = GraphKey::generate();
        let other = GraphKey::generate();
        let roster = GroupRoster {
            group_id: "perth-4wd".into(),
            members: vec!["alice@social.au".into()],
        };
        let blob = encrypt_group_roster(&key, &roster).unwrap();
        assert!(decrypt_group_roster(&other, &blob).is_err());
    }

    #[test]
    fn tamper_detected() {
        let key = GraphKey::generate();
        let meta = PrivateMetadata {
            owner_handle: "alice@social.au".into(),
            display_name: "Alice".into(),
            bio: "Gardener in Mandurah".into(),
            locale: "en-AU".into(),
        };
        let mut blob = encrypt_private_metadata(&key, &meta).unwrap();
        let mut bytes = hex::decode(&blob.ciphertext_hex).unwrap();
        bytes[0] ^= 0xff;
        blob.ciphertext_hex = hex::encode(bytes);
        assert!(decrypt_private_metadata(&key, &blob).is_err());
    }
}
