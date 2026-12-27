// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unified FairSocial node. In-memory demo state; production deployments pin
//! storage to the country pack's allowed regions.

use activitypub_core::{
    carousel, event, feed, group, marketplace_offer, mutual_handshake, nodeinfo_document, note,
    well_known_document, FairSocialNodeDocument, FederationHandshake, NodeInfoDocument,
};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use contextual_ad_engine::{AdBid, AdEngine, Board};
use ed25519_dalek::SigningKey;
use local_billing_tax::{country, load_country_file, CountryConfig, CountryFile, TaxLedger};
use media_cloak_wasm::{issue_hmac_token, verify_hmac_token, CapabilityClaims};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tower_http::cors::CorsLayer;
use zk_social_graph::{server_store_record, EncryptedBlob};

#[derive(Clone)]
pub struct AppState {
    pub country_file: CountryFile,
    pub country_code: String,
    pub signing: SigningKey,
    pub media_secret: Vec<u8>,
    pub ads: Arc<Mutex<AdEngine>>,
    pub graph_blobs: Arc<Mutex<Vec<EncryptedBlob>>>,
    pub media: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl AppState {
    pub fn demo(country_code: &str) -> anyhow::Result<Self> {
        let pack = include_str!("../../../country.toml");
        let country_file = load_country_file(pack)?;
        let _cfg = country(&country_file, country_code)?;
        Ok(Self {
            country_file,
            country_code: country_code.to_ascii_lowercase(),
            signing: SigningKey::from_bytes(&[11u8; 32]),
            media_secret: b"fairsocial-media-capability-secret".to_vec(),
            ads: Arc::new(Mutex::new(AdEngine::default())),
            graph_blobs: Arc::new(Mutex::new(Vec::new())),
            media: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    pub fn cfg(&self) -> &CountryConfig {
        country(&self.country_file, &self.country_code).expect("country pack")
    }

    pub fn well_known(&self) -> FairSocialNodeDocument {
        well_known_document(self.cfg(), &self.country_file.default, &self.signing)
    }

    pub fn nodeinfo(&self) -> NodeInfoDocument {
        nodeinfo_document(self.cfg(), &self.country_file.default)
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/.well-known/fairsocial-node.json", get(well_known))
        .route("/.well-known/nodeinfo", get(nodeinfo_index))
        .route("/nodeinfo/2.0", get(nodeinfo))
        .route("/api/v1/brand", get(brand))
        .route("/.well-known/warrant-canary.txt", get(canary))
        .route("/api/v1/feed", get(get_feed))
        .route("/api/v1/groups", get(get_groups))
        .route("/api/v1/events", get(get_events))
        .route("/api/v1/marketplace", get(get_marketplace))
        .route("/api/v1/ads/bid", post(post_bid))
        .route("/api/v1/ads/serve", post(serve_ad))
        .route("/api/v1/ads/impressions", get(ad_impressions))
        .route("/api/v1/tax/ledger", get(tax_ledger))
        .route("/api/v1/graph/ciphertext", post(store_graph))
        .route("/api/v1/media/capability", post(issue_capability))
        .route("/api/v1/media/{id}", get(get_media))
        .route("/api/v1/federation/handshake", post(handshake))
        .route("/api/v1/messages/seal-demo", post(seal_demo))
        .route("/api/v1/migrate/psi", post(psi_match))
        .route("/inbox", post(inbox))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({"ok": true, "service": "fairsocial-node"}))
}

async fn well_known(State(state): State<AppState>) -> Json<FairSocialNodeDocument> {
    Json(state.well_known())
}

async fn nodeinfo_index(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "links": [{
            "rel": "http://nodeinfo.diaspora.software/ns/schema/2.0",
            "href": format!("https://{}/nodeinfo/2.0", state.cfg().primary_domain)
        }]
    }))
}

async fn nodeinfo(State(state): State<AppState>) -> Json<NodeInfoDocument> {
    Json(state.nodeinfo())
}

#[derive(Deserialize)]
struct BrandQuery {
    lang: Option<String>,
}

async fn brand(State(state): State<AppState>, Query(q): Query<BrandQuery>) -> Json<serde_json::Value> {
    let cfg = state.cfg();
    let lang = q.lang.unwrap_or_else(|| "en".into());
    Json(serde_json::json!({
        "protocol_id": state.country_file.default.protocol_id,
        "display_name": cfg.display_name,
        "localized_display_name": cfg.localized_display_name(&lang),
        "local_names": cfg.local_names,
        "country_code": cfg.country_code,
        "primary_domain": cfg.primary_domain
    }))
}

async fn canary(State(state): State<AppState>) -> String {
    format!(
        "FairSocial warrant canary for {} ({}).\nNo gag order requiring covert surveillance backdoors is in force.\n",
        state.cfg().display_name,
        state.cfg().primary_domain
    )
}

async fn get_feed(State(state): State<AppState>) -> Json<activitypub_core::OrderedCollection> {
    let domain = &state.cfg().primary_domain;
    Json(feed(
        &format!("https://{domain}/feed"),
        vec![
            note(
                &format!("https://{domain}/notes/1"),
                &format!("alice@{domain}"),
                "Coastal morning in Mandurah. Photos cloaked on device.",
            ),
            carousel(
                &format!("https://{domain}/notes/2"),
                &format!("alice@{domain}"),
                "Weekend carousel",
                vec!["/api/v1/media/demo?cap=required".into()],
            ),
        ],
    ))
}

async fn get_groups(State(state): State<AppState>) -> Json<activitypub_core::OrderedCollection> {
    let domain = &state.cfg().primary_domain;
    Json(feed(
        &format!("https://{domain}/groups"),
        vec![
            group(
                &format!("https://{domain}/groups/gardening"),
                "WA Gardening & Outdoors",
                "WA-Perth",
                "Gardening",
            ),
            group(
                &format!("https://{domain}/groups/4wd"),
                "Perth 4WD & Touring",
                "WA-Perth",
                "4WD",
            ),
        ],
    ))
}

async fn get_events(State(state): State<AppState>) -> Json<activitypub_core::OrderedCollection> {
    let domain = &state.cfg().primary_domain;
    Json(feed(
        &format!("https://{domain}/events"),
        vec![event(
            &format!("https://{domain}/events/1"),
            "Mandurah foreshore cleanup",
            "2026-01-18T08:00:00Z",
            "Mandurah",
        )],
    ))
}

async fn get_marketplace(State(state): State<AppState>) -> Json<activitypub_core::OrderedCollection> {
    let domain = &state.cfg().primary_domain;
    Json(feed(
        &format!("https://{domain}/marketplace"),
        vec![marketplace_offer(
            &format!("https://{domain}/marketplace/1"),
            &format!("bob@{domain}"),
            "Roof rack",
            "AUD 120",
            "WA-Perth",
        )],
    ))
}

async fn post_bid(
    State(state): State<AppState>,
    Json(bid): Json<AdBid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    state
        .ads
        .lock()
        .unwrap()
        .submit_bid(bid)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({"accepted": true})))
}

#[derive(Deserialize)]
struct ServeRequest {
    region: String,
    topic: String,
}

async fn serve_ad(
    State(state): State<AppState>,
    Json(req): Json<ServeRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let board = Board::new(req.region, req.topic).map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let mut ads = state.ads.lock().unwrap();
    let (result, invoice) = ads
        .serve_and_bill(&board, &state.country_file, &state.country_code)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({
        "auction": result,
        "invoice": invoice,
        "tracking": "none"
    })))
}

async fn ad_impressions(State(state): State<AppState>) -> Json<serde_json::Value> {
    let ads = state.ads.lock().unwrap();
    Json(contextual_ad_engine::public_impression_report(&ads.impressions))
}

async fn tax_ledger(State(state): State<AppState>) -> Json<local_billing_tax::LedgerSummary> {
    let ads = state.ads.lock().unwrap();
    Json(ads.tax_ledger.summary())
}

async fn store_graph(
    State(state): State<AppState>,
    Json(blob): Json<EncryptedBlob>,
) -> Json<serde_json::Value> {
    let record = server_store_record(&blob);
    state.graph_blobs.lock().unwrap().push(blob);
    Json(record)
}

#[derive(Deserialize)]
struct CapRequest {
    media_id: String,
}

#[derive(Serialize)]
struct CapResponse {
    token: String,
    ttl_seconds: u64,
    url: String,
}

async fn issue_capability(
    State(state): State<AppState>,
    Json(req): Json<CapRequest>,
) -> Result<Json<CapResponse>, (StatusCode, String)> {
    let ttl = state.cfg().infrastructure.media_capability_token_ttl_seconds;
    let claims = CapabilityClaims {
        media_id: req.media_id.clone(),
        expires_at_unix: now_unix() + ttl,
        country_code: state.cfg().country_code.clone(),
    };
    let token = issue_hmac_token(&state.media_secret, &claims)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(CapResponse {
        url: media_cloak_wasm::media_url(&req.media_id, &token),
        token,
        ttl_seconds: ttl,
    }))
}

#[derive(Deserialize)]
struct CapQuery {
    cap: Option<String>,
}

async fn get_media(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<CapQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let token = q.cap.ok_or((StatusCode::UNAUTHORIZED, "capability token required".into()))?;
    let claims = verify_hmac_token(&state.media_secret, &token, now_unix())
        .map_err(|e| (StatusCode::UNAUTHORIZED, e.to_string()))?;
    if claims.media_id != id {
        return Err((StatusCode::UNAUTHORIZED, "token media mismatch".into()));
    }
    let media = state.media.lock().unwrap();
    Ok(Json(serde_json::json!({
        "media_id": id,
        "present": media.contains_key(&id),
        "capability_ok": true
    })))
}

async fn handshake(
    State(state): State<AppState>,
    Json(peer): Json<FairSocialNodeDocument>,
) -> Result<Json<FederationHandshake>, (StatusCode, String)> {
    mutual_handshake(&state.well_known(), &peer).map(Json).map_err(|e| (StatusCode::FORBIDDEN, e.to_string()))
}

async fn seal_demo() -> Json<serde_json::Value> {
    let alice = matrix_mls_engine::MemberSecrets::generate("alice@social.au");
    let bob = matrix_mls_engine::MemberSecrets::generate("bob@social.uk");
    let envelope = matrix_mls_engine::seal_sender(&bob.public(), &alice.handle, b"hello from sealed sender")
        .expect("seal");
    let opened = matrix_mls_engine::open_sealed_sender(&bob, &envelope).expect("open");
    Json(serde_json::json!({
        "recipient": envelope.recipient,
        "wire_hides_sender": !serde_json::to_string(&envelope).unwrap().contains("alice@social.au"),
        "opened_sender": opened.0,
        "mls_max_group_members": matrix_mls_engine::MAX_GROUP_MEMBERS
    }))
}

#[derive(Deserialize)]
struct PsiRequest {
    local_contact_hashes_blinded: Vec<String>,
    directory_contact_hashes: Vec<String>,
    psi_secret: String,
}

async fn psi_match(Json(req): Json<PsiRequest>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let server = archive_migrator_wasm::server_blind_directory(
        &req.directory_contact_hashes,
        req.psi_secret.as_bytes(),
    )
    .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let matched = archive_migrator_wasm::psi_intersect(&req.local_contact_hashes_blinded, &server);
    Ok(Json(serde_json::json!({
        "match_count": matched.len(),
        "raw_contacts_received": false
    })))
}

async fn inbox(Json(activity): Json<serde_json::Value>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "accepted": true,
        "type": activity.get("type").cloned().unwrap_or(serde_json::json!("Unknown"))
    }))
}

#[allow(dead_code)]
fn _tax_ledger_type_check(_: TaxLedger) {}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    async fn json_get(app: Router, uri: &str) -> (StatusCode, serde_json::Value) {
        let response = app
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value = serde_json::from_slice(&bytes).unwrap_or(serde_json::json!({}));
        (status, value)
    }

    #[tokio::test]
    async fn well_known_and_feed() {
        let app = router(AppState::demo("au").unwrap());
        let (status, doc) = json_get(app.clone(), "/.well-known/fairsocial-node.json").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(doc["primary_domain"], "social.au");
        assert_eq!(doc["protocol_id"], "fairsocial");
        assert_eq!(doc["display_name"], "FairSocial Australia");
        assert_eq!(doc["data_residency"]["enforced"], true);
        let (status, info) = json_get(app.clone(), "/nodeinfo/2.0").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(info["software"]["name"], "fairsocial");
        assert_eq!(info["metadata"]["display_name"], "FairSocial Australia");
        let (status, brand) = json_get(app.clone(), "/api/v1/brand?lang=en-AU").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(brand["localized_display_name"], "FairSocial Australia");
        let (status, feed) = json_get(app, "/api/v1/feed").await;
        assert_eq!(status, StatusCode::OK);
        assert!(feed["total_items"].as_u64().unwrap() >= 1);
    }

    #[tokio::test]
    async fn ads_tax_and_capability_flow() {
        let state = AppState::demo("au").unwrap();
        let app = router(state);
        let bid = serde_json::json!({
            "advertiser_business_id": "51824753556",
            "board": {"region": "WA-Perth", "topic": "Gardening"},
            "amount": 1000.0,
            "creative_text": "Native gardens"
        });
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/ads/bid")
                    .header("content-type", "application/json")
                    .body(Body::from(bid.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let serve = serde_json::json!({"region": "WA-Perth", "topic": "Gardening"});
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/ads/serve")
                    .header("content-type", "application/json")
                    .body(Body::from(serve.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["invoice"]["indirect_tax"], 100.0);
        assert_eq!(body["invoice"]["offshore_ip_royalty"], 0.0);
        assert_eq!(body["tracking"], "none");

        let (status, ledger) = json_get(app.clone(), "/api/v1/tax/ledger").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ledger["offshore_ip_royalty"], 0.0);
        assert_eq!(ledger["indirect_tax"], 100.0);

        let cap_req = serde_json::json!({"media_id": "demo"});
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/media/capability")
                    .header("content-type", "application/json")
                    .body(Body::from(cap_req.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let cap: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let token = cap["token"].as_str().unwrap();
        let (status, media) = json_get(app.clone(), &format!("/api/v1/media/demo?cap={token}")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(media["capability_ok"], true);

        let (status, _) = json_get(app, "/api/v1/media/demo").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn federation_handshake_au_uk() {
        let au = AppState::demo("au").unwrap();
        let uk = AppState::demo("uk").unwrap();
        let app = router(au);
        let peer = uk.well_known();
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/federation/handshake")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_string(&peer).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["accepted"], true);
        assert_eq!(body["peer_domain"], "social.uk");
        assert_eq!(body["protocol_id"], "fairsocial");
        assert_eq!(body["peer_display_name"], "FairSocial UK");
        assert_eq!(body["local_display_name"], "FairSocial Australia");
    }
}
