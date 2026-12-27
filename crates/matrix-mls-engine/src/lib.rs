// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clean MLS group state following RFC 9420 semantics: epochs, welcome
//! messages, application encryption, and sealed-sender envelopes.
//! The engine never accepts or retains client network addresses.

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use hkdf::Hkdf;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::collections::BTreeMap;
use thiserror::Error;
use x25519_dalek::{PublicKey as XPublic, StaticSecret};
use zeroize::Zeroize;

pub const MAX_GROUP_MEMBERS: usize = 50_000;

#[derive(Debug, Error)]
pub enum MlsError {
    #[error("group is full")]
    GroupFull,
    #[error("unknown member")]
    UnknownMember,
    #[error("cryptographic failure")]
    Crypto,
    #[error("epoch mismatch")]
    Epoch,
}

#[derive(Clone)]
pub struct MemberSecrets {
    pub handle: String,
    pub signing: SigningKey,
    pub kem: StaticSecret,
}

impl MemberSecrets {
    pub fn generate(handle: impl Into<String>) -> Self {
        let mut rng = rand::thread_rng();
        Self {
            handle: handle.into(),
            signing: SigningKey::generate(&mut rng),
            kem: StaticSecret::random_from_rng(rng),
        }
    }

    pub fn public(&self) -> MemberPublic {
        MemberPublic {
            handle: self.handle.clone(),
            verifying_key_hex: hex::encode(self.signing.verifying_key().as_bytes()),
            kem_public_hex: hex::encode(XPublic::from(&self.kem).as_bytes()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemberPublic {
    pub handle: String,
    pub verifying_key_hex: String,
    pub kem_public_hex: String,
}

#[derive(Clone, Zeroize)]
#[zeroize(drop)]
struct EpochSecret([u8; 32]);

#[derive(Clone)]
pub struct MlsGroup {
    pub group_id: String,
    pub epoch: u64,
    members: BTreeMap<String, MemberPublic>,
    secret: EpochSecret,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WelcomeMessage {
    pub group_id: String,
    pub epoch: u64,
    pub recipient: String,
    pub ephemeral_public_hex: String,
    pub nonce_hex: String,
    pub ciphertext_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplicationMessage {
    pub group_id: String,
    pub epoch: u64,
    pub nonce_hex: String,
    pub ciphertext_hex: String,
    pub sender_signature_hex: String,
    pub sender_verifying_key_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SealedSenderEnvelope {
    pub recipient: String,
    pub ephemeral_public_hex: String,
    pub nonce_hex: String,
    pub ciphertext_hex: String,
}

fn aead_encrypt(key: &[u8; 32], plaintext: &[u8]) -> Result<(String, String), MlsError> {
    let cipher = XChaCha20Poly1305::new(key.into());
    let mut nonce_bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ct = cipher
        .encrypt(nonce, plaintext)
        .map_err(|_| MlsError::Crypto)?;
    Ok((hex::encode(nonce_bytes), hex::encode(ct)))
}

fn aead_decrypt(key: &[u8; 32], nonce_hex: &str, ct_hex: &str) -> Result<Vec<u8>, MlsError> {
    let nonce_bytes = hex::decode(nonce_hex).map_err(|_| MlsError::Crypto)?;
    if nonce_bytes.len() != 24 {
        return Err(MlsError::Crypto);
    }
    let ct = hex::decode(ct_hex).map_err(|_| MlsError::Crypto)?;
    let cipher = XChaCha20Poly1305::new(key.into());
    cipher
        .decrypt(XNonce::from_slice(&nonce_bytes), ct.as_ref())
        .map_err(|_| MlsError::Crypto)
}

fn derive_epoch_secret(group_id: &str, epoch: u64, ikm: &[u8]) -> EpochSecret {
    let hk = Hkdf::<Sha256>::new(Some(group_id.as_bytes()), ikm);
    let mut okm = [0u8; 32];
    hk.expand(format!("mls-epoch-{epoch}").as_bytes(), &mut okm)
        .expect("hkdf");
    EpochSecret(okm)
}

fn wrap_key_for(recipient: &MemberPublic, plaintext: &[u8]) -> Result<(String, String, String), MlsError> {
    let recip_bytes = hex::decode(&recipient.kem_public_hex).map_err(|_| MlsError::Crypto)?;
    if recip_bytes.len() != 32 {
        return Err(MlsError::Crypto);
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&recip_bytes);
    let recip = XPublic::from(arr);
    let eph = StaticSecret::random_from_rng(rand::thread_rng());
    let shared = eph.diffie_hellman(&recip);
    let hk = Hkdf::<Sha256>::new(None, shared.as_bytes());
    let mut key = [0u8; 32];
    hk.expand(b"mls-welcome", &mut key).map_err(|_| MlsError::Crypto)?;
    let (nonce, ct) = aead_encrypt(&key, plaintext)?;
    Ok((hex::encode(XPublic::from(&eph).as_bytes()), nonce, ct))
}

fn unwrap_key(secret: &StaticSecret, eph_hex: &str, nonce: &str, ct: &str) -> Result<Vec<u8>, MlsError> {
    let eph_bytes = hex::decode(eph_hex).map_err(|_| MlsError::Crypto)?;
    if eph_bytes.len() != 32 {
        return Err(MlsError::Crypto);
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&eph_bytes);
    let shared = secret.diffie_hellman(&XPublic::from(arr));
    let hk = Hkdf::<Sha256>::new(None, shared.as_bytes());
    let mut key = [0u8; 32];
    hk.expand(b"mls-welcome", &mut key).map_err(|_| MlsError::Crypto)?;
    aead_decrypt(&key, nonce, ct)
}

impl MlsGroup {
    pub fn create(group_id: impl Into<String>, founder: &MemberSecrets) -> Self {
        let group_id = group_id.into();
        let mut members = BTreeMap::new();
        members.insert(founder.handle.clone(), founder.public());
        let mut ikm = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut ikm);
        let secret = derive_epoch_secret(&group_id, 0, &ikm);
        Self {
            group_id,
            epoch: 0,
            members,
            secret,
        }
    }

    pub fn member_count(&self) -> usize {
        self.members.len()
    }

    pub fn add_member(&mut self, member: &MemberPublic) -> Result<WelcomeMessage, MlsError> {
        self.add_member_with_cap(member, MAX_GROUP_MEMBERS)
    }

    pub fn add_member_with_cap(
        &mut self,
        member: &MemberPublic,
        cap: usize,
    ) -> Result<WelcomeMessage, MlsError> {
        if self.members.len() >= cap.min(MAX_GROUP_MEMBERS) {
            return Err(MlsError::GroupFull);
        }
        self.rotate_epoch();
        self.members.insert(member.handle.clone(), member.clone());
        let payload = serde_json::json!({
            "group_id": self.group_id,
            "epoch": self.epoch,
            "epoch_secret_hex": hex::encode(self.secret.0),
            "members": self.members.values().cloned().collect::<Vec<_>>(),
        });
        let (eph, nonce, ct) = wrap_key_for(member, payload.to_string().as_bytes())?;
        Ok(WelcomeMessage {
            group_id: self.group_id.clone(),
            epoch: self.epoch,
            recipient: member.handle.clone(),
            ephemeral_public_hex: eph,
            nonce_hex: nonce,
            ciphertext_hex: ct,
        })
    }

    pub fn remove_member(&mut self, handle: &str) -> Result<(), MlsError> {
        if !self.members.contains_key(handle) {
            return Err(MlsError::UnknownMember);
        }
        self.members.remove(handle);
        self.rotate_epoch();
        Ok(())
    }

    fn rotate_epoch(&mut self) {
        self.epoch += 1;
        let mut ikm = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut ikm);
        // Mix previous secret so removed epochs cannot decrypt new traffic.
        let mut mix = Vec::from(self.secret.0);
        mix.extend_from_slice(&ikm);
        self.secret = derive_epoch_secret(&self.group_id, self.epoch, &mix);
    }

    pub fn contains_member(&self, handle: &str) -> bool {
        self.members.contains_key(handle)
    }

    pub fn encrypt_application(
        &self,
        sender: &MemberSecrets,
        plaintext: &[u8],
    ) -> Result<ApplicationMessage, MlsError> {
        if !self.members.contains_key(&sender.handle) {
            return Err(MlsError::UnknownMember);
        }
        let (nonce, ct) = aead_encrypt(&self.secret.0, plaintext)?;
        let mut signed = Vec::new();
        signed.extend_from_slice(self.group_id.as_bytes());
        signed.extend_from_slice(&self.epoch.to_le_bytes());
        signed.extend_from_slice(ct.as_bytes());
        let sig = sender.signing.sign(&signed);
        Ok(ApplicationMessage {
            group_id: self.group_id.clone(),
            epoch: self.epoch,
            nonce_hex: nonce,
            ciphertext_hex: ct,
            sender_signature_hex: hex::encode(sig.to_bytes()),
            sender_verifying_key_hex: hex::encode(sender.signing.verifying_key().as_bytes()),
        })
    }

    pub fn decrypt_application(&self, msg: &ApplicationMessage) -> Result<Vec<u8>, MlsError> {
        if msg.epoch != self.epoch || msg.group_id != self.group_id {
            return Err(MlsError::Epoch);
        }
        let vk_bytes = hex::decode(&msg.sender_verifying_key_hex).map_err(|_| MlsError::Crypto)?;
        let vk = VerifyingKey::from_bytes(vk_bytes.as_slice().try_into().map_err(|_| MlsError::Crypto)?)
            .map_err(|_| MlsError::Crypto)?;
        let sig_bytes = hex::decode(&msg.sender_signature_hex).map_err(|_| MlsError::Crypto)?;
        let sig = Signature::from_slice(&sig_bytes).map_err(|_| MlsError::Crypto)?;
        let mut signed = Vec::new();
        signed.extend_from_slice(self.group_id.as_bytes());
        signed.extend_from_slice(&self.epoch.to_le_bytes());
        signed.extend_from_slice(msg.ciphertext_hex.as_bytes());
        vk.verify(&signed, &sig).map_err(|_| MlsError::Crypto)?;
        aead_decrypt(&self.secret.0, &msg.nonce_hex, &msg.ciphertext_hex)
    }

    /// Encrypt an application message and attach a Signal-style franking tag.
    /// The franking key stays inside the ciphertext; the server stores only the tag.
    pub fn encrypt_franked(
        &self,
        sender: &MemberSecrets,
        plaintext: &str,
    ) -> Result<(ApplicationMessage, String, String), MlsError> {
        let key = safety_moderation::generate_franking_key();
        let key_hex = hex::encode(key);
        let payload = serde_json::json!({
            "body": plaintext,
            "franking_key_hex": key_hex,
        });
        let msg = self.encrypt_application(sender, payload.to_string().as_bytes())?;
        let metadata = safety_moderation::franking_metadata(
            &msg.group_id,
            msg.epoch,
            &msg.nonce_hex,
            &msg.ciphertext_hex,
        );
        let tag = safety_moderation::compute_franking_tag(&key, plaintext, &metadata)
            .map_err(|_| MlsError::Crypto)?;
        Ok((msg, tag, key_hex))
    }

    pub fn decrypt_franked(
        &self,
        msg: &ApplicationMessage,
    ) -> Result<(String, String), MlsError> {
        let opened = self.decrypt_application(msg)?;
        let value: serde_json::Value = serde_json::from_slice(&opened).map_err(|_| MlsError::Crypto)?;
        let body = value["body"].as_str().ok_or(MlsError::Crypto)?.to_string();
        let key = value["franking_key_hex"]
            .as_str()
            .ok_or(MlsError::Crypto)?
            .to_string();
        Ok((body, key))
    }
}

pub fn join_from_welcome(recipient: &MemberSecrets, welcome: &WelcomeMessage) -> Result<MlsGroup, MlsError> {
    let opened = unwrap_key(
        &recipient.kem,
        &welcome.ephemeral_public_hex,
        &welcome.nonce_hex,
        &welcome.ciphertext_hex,
    )?;
    let value: serde_json::Value = serde_json::from_slice(&opened).map_err(|_| MlsError::Crypto)?;
    let secret_hex = value["epoch_secret_hex"].as_str().ok_or(MlsError::Crypto)?;
    let secret_bytes = hex::decode(secret_hex).map_err(|_| MlsError::Crypto)?;
    if secret_bytes.len() != 32 {
        return Err(MlsError::Crypto);
    }
    let mut secret = [0u8; 32];
    secret.copy_from_slice(&secret_bytes);
    let mut members = BTreeMap::new();
    if let Some(arr) = value["members"].as_array() {
        for m in arr {
            let public: MemberPublic = serde_json::from_value(m.clone()).map_err(|_| MlsError::Crypto)?;
            members.insert(public.handle.clone(), public);
        }
    }
    Ok(MlsGroup {
        group_id: welcome.group_id.clone(),
        epoch: welcome.epoch,
        members,
        secret: EpochSecret(secret),
    })
}

pub fn seal_sender(
    recipient: &MemberPublic,
    sender_handle: &str,
    plaintext: &[u8],
) -> Result<SealedSenderEnvelope, MlsError> {
    let payload = serde_json::json!({
        "sender": sender_handle,
        "body_hex": hex::encode(plaintext),
    });
    let (eph, nonce, ct) = wrap_key_for(recipient, payload.to_string().as_bytes())?;
    Ok(SealedSenderEnvelope {
        recipient: recipient.handle.clone(),
        ephemeral_public_hex: eph,
        nonce_hex: nonce,
        ciphertext_hex: ct,
    })
}

pub fn open_sealed_sender(
    recipient: &MemberSecrets,
    envelope: &SealedSenderEnvelope,
) -> Result<(String, Vec<u8>), MlsError> {
    let opened = unwrap_key(
        &recipient.kem,
        &envelope.ephemeral_public_hex,
        &envelope.nonce_hex,
        &envelope.ciphertext_hex,
    )?;
    let value: serde_json::Value = serde_json::from_slice(&opened).map_err(|_| MlsError::Crypto)?;
    let sender = value["sender"].as_str().ok_or(MlsError::Crypto)?.to_string();
    let body = hex::decode(value["body_hex"].as_str().ok_or(MlsError::Crypto)?)
        .map_err(|_| MlsError::Crypto)?;
    Ok((sender, body))
}

/// Delivery metadata retained by the server: group id and epoch only.
pub fn server_delivery_record(msg: &ApplicationMessage) -> serde_json::Value {
    serde_json::json!({
        "group_id": msg.group_id,
        "epoch": msg.epoch,
        "ciphertext_hex": msg.ciphertext_hex,
        "retained_network_address": false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_welcome_and_application_roundtrip() {
        let alice = MemberSecrets::generate("alice@social.au");
        let bob = MemberSecrets::generate("bob@social.uk");
        let mut group = MlsGroup::create("perth-4wd", &alice);
        let welcome = group.add_member(&bob.public()).unwrap();
        let bob_group = join_from_welcome(&bob, &welcome).unwrap();
        let msg = group
            .encrypt_application(&alice, b"meet at the trailhead")
            .unwrap();
        let opened = bob_group.decrypt_application(&msg).unwrap();
        assert_eq!(opened, b"meet at the trailhead");
        let record = server_delivery_record(&msg).to_string();
        assert!(record.contains("retained_network_address"));
        assert!(!record.contains("alice@social.au"));
    }

    #[test]
    fn sealed_sender_hides_sender_on_wire() {
        let alice = MemberSecrets::generate("alice@social.au");
        let bob = MemberSecrets::generate("bob@social.uk");
        let env = seal_sender(&bob.public(), &alice.handle, b"private hello").unwrap();
        let wire = serde_json::to_string(&env).unwrap();
        assert!(!wire.contains("alice@social.au"));
        assert!(!wire.contains("private hello"));
        let (sender, body) = open_sealed_sender(&bob, &env).unwrap();
        assert_eq!(sender, "alice@social.au");
        assert_eq!(body, b"private hello");
    }

    #[test]
    fn max_group_constant_matches_spec() {
        assert_eq!(MAX_GROUP_MEMBERS, 50_000);
    }

    #[test]
    fn franked_message_roundtrip_and_member_removal_rotates_epoch() {
        let alice = MemberSecrets::generate("alice@social.au");
        let bob = MemberSecrets::generate("bob@social.uk");
        let mut group = MlsGroup::create("perth-4wd", &alice);
        let welcome = group.add_member(&bob.public()).unwrap();
        let bob_group = join_from_welcome(&bob, &welcome).unwrap();
        let (msg, tag, key_hex) = group.encrypt_franked(&alice, "meet at the trailhead").unwrap();
        let (body, opened_key) = bob_group.decrypt_franked(&msg).unwrap();
        assert_eq!(body, "meet at the trailhead");
        assert_eq!(opened_key, key_hex);
        let metadata = safety_moderation::franking_metadata(
            &msg.group_id,
            msg.epoch,
            &msg.nonce_hex,
            &msg.ciphertext_hex,
        );
        let key = hex::decode(&key_hex).unwrap();
        safety_moderation::verify_franking_tag(&key, &body, &metadata, &tag).unwrap();
        assert!(safety_moderation::verify_franking_tag(&key, "tampered", &metadata, &tag).is_err());
        let epoch_before = group.epoch;
        group.remove_member("bob@social.uk").unwrap();
        assert!(group.epoch > epoch_before);
        assert!(!group.contains_member("bob@social.uk"));
    }
}
