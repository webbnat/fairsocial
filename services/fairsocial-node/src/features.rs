// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::db::{self, ChatMessageRecord, ChatRoom, GroupPost, GroupRecord, Listing, ModerationReport};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::Json;
use futures_util::stream::Stream;
use matrix_mls_engine::MemberPublic;
use safety_moderation::{
    category_requires_takedown, franking_metadata, screen_public_surface, verify_franking_tag,
    visibility_after_decision, ModerationDecision, PublicSurfaceAction, VISIBILITY_AUTHOR_ONLY,
    VISIBILITY_PUBLIC,
};
use serde::Deserialize;
use std::convert::Infallible;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

type ApiError = (StatusCode, String);
type ApiResult<T> = Result<T, ApiError>;

fn db_err(err: rusqlite::Error) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, err.to_string())
}

fn lock_db(state: &AppState) -> ApiResult<std::sync::MutexGuard<'_, rusqlite::Connection>> {
    state
        .db
        .lock()
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "db lock".into()))
}

#[derive(Deserialize)]
pub struct ViewerQuery {
    pub category: Option<String>,
    pub region: Option<String>,
    pub viewer: Option<String>,
}

#[derive(Deserialize)]
pub struct CreateListing {
    pub title: String,
    pub body: String,
    pub category: String,
    pub region: String,
    pub price_label: String,
    pub seller_handle: String,
}

#[derive(Deserialize)]
pub struct PatchListing {
    pub listing_status: String,
}

pub async fn list_marketplace(
    State(state): State<AppState>,
    Query(q): Query<ViewerQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let conn = lock_db(&state)?;
    let items = db::list_listings(
        &conn,
        q.category.as_deref(),
        q.region.as_deref(),
        q.viewer.as_deref(),
    )
    .map_err(db_err)?;
    Ok(Json(serde_json::json!({ "items": items, "total": items.len() })))
}

pub async fn create_listing(
    State(state): State<AppState>,
    Json(req): Json<CreateListing>,
) -> ApiResult<(StatusCode, Json<Listing>)> {
    let screening = screen_public_surface(
        &format!("{} {}", req.title, req.body),
        &state.cfg().legal_compliance,
    );
    if screening.action == PublicSurfaceAction::StatutoryTakedown {
        queue_public_flag(
            &state,
            "marketplace",
            "rejected",
            screening.category.as_deref().unwrap_or("terrorism_extremism"),
            screening.statutory_basis.as_deref().unwrap_or(""),
            None,
        )?;
        return Err((
            StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS,
            "statutory_takedown".into(),
        ));
    }
    let listing = Listing {
        id: db::new_id(),
        title: req.title,
        body: req.body,
        category: req.category,
        region: req.region,
        price_label: req.price_label,
        seller_handle: req.seller_handle,
        listing_status: "available".into(),
        visibility: None,
    };
    {
        let conn = lock_db(&state)?;
        db::insert_listing(&conn, &listing, &screening.visibility).map_err(db_err)?;
    }
    if screening.action == PublicSurfaceAction::RestrictPublicVisibility {
        queue_public_flag(
            &state,
            "marketplace",
            &listing.id,
            screening.category.as_deref().unwrap_or("hate_speech_incitement"),
            screening.statutory_basis.as_deref().unwrap_or(""),
            Some(&listing.seller_handle),
        )?;
    }
    Ok((StatusCode::CREATED, Json(listing)))
}

pub async fn patch_listing(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<PatchListing>,
) -> ApiResult<Json<serde_json::Value>> {
    if !matches!(req.listing_status.as_str(), "available" | "sold") {
        return Err((StatusCode::BAD_REQUEST, "listing_status must be available or sold".into()));
    }
    let conn = lock_db(&state)?;
    let changed = db::update_listing_status(&conn, &id, &req.listing_status).map_err(db_err)?;
    if changed == 0 {
        return Err((StatusCode::NOT_FOUND, "listing not found".into()));
    }
    Ok(Json(serde_json::json!({ "id": id, "listing_status": req.listing_status })))
}

pub async fn delete_listing(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let conn = lock_db(&state)?;
    let changed = db::delete_listing(&conn, &id).map_err(db_err)?;
    if changed == 0 {
        return Err((StatusCode::NOT_FOUND, "listing not found".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct CreateGroup {
    pub name: String,
    pub description: String,
    pub region: String,
    pub topic: String,
    pub founder_handle: String,
}

#[derive(Deserialize)]
pub struct MemberBody {
    pub member_handle: String,
}

#[derive(Deserialize)]
pub struct CreatePost {
    pub author_handle: String,
    pub body: String,
}

pub async fn list_groups(
    State(state): State<AppState>,
    Query(q): Query<ViewerQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let conn = lock_db(&state)?;
    let items = db::list_groups(&conn, q.viewer.as_deref()).map_err(db_err)?;
    Ok(Json(serde_json::json!({ "items": items, "total": items.len() })))
}

pub async fn create_group(
    State(state): State<AppState>,
    Json(req): Json<CreateGroup>,
) -> ApiResult<(StatusCode, Json<GroupRecord>)> {
    let screening = screen_public_surface(
        &format!("{} {}", req.name, req.description),
        &state.cfg().legal_compliance,
    );
    if screening.action == PublicSurfaceAction::StatutoryTakedown {
        queue_public_flag(
            &state,
            "group",
            "rejected",
            screening.category.as_deref().unwrap_or("terrorism_extremism"),
            screening.statutory_basis.as_deref().unwrap_or(""),
            None,
        )?;
        return Err((
            StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS,
            "statutory_takedown".into(),
        ));
    }
    let group = GroupRecord {
        id: db::new_id(),
        name: req.name,
        description: req.description,
        region: req.region,
        topic: req.topic,
        founder_handle: req.founder_handle,
        member_count: 1,
        visibility: None,
    };
    {
        let conn = lock_db(&state)?;
        db::insert_group(&conn, &group, &screening.visibility).map_err(db_err)?;
    }
    if screening.action == PublicSurfaceAction::RestrictPublicVisibility {
        queue_public_flag(
            &state,
            "group",
            &group.id,
            screening.category.as_deref().unwrap_or("hate_speech_incitement"),
            screening.statutory_basis.as_deref().unwrap_or(""),
            Some(&group.founder_handle),
        )?;
    }
    Ok((StatusCode::CREATED, Json(group)))
}

pub async fn join_group(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<MemberBody>,
) -> ApiResult<Json<serde_json::Value>> {
    let conn = lock_db(&state)?;
    if !db::group_exists(&conn, &id).map_err(db_err)? {
        return Err((StatusCode::NOT_FOUND, "group not found".into()));
    }
    db::join_group(&conn, &id, &req.member_handle).map_err(db_err)?;
    Ok(Json(serde_json::json!({ "joined": true, "group_id": id })))
}

pub async fn leave_group(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<MemberBody>,
) -> ApiResult<Json<serde_json::Value>> {
    let conn = lock_db(&state)?;
    db::leave_group(&conn, &id, &req.member_handle).map_err(db_err)?;
    Ok(Json(serde_json::json!({ "left": true, "group_id": id })))
}

pub async fn create_group_post(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<CreatePost>,
) -> ApiResult<(StatusCode, Json<GroupPost>)> {
    let screening = screen_public_surface(&req.body, &state.cfg().legal_compliance);
    if screening.action == PublicSurfaceAction::StatutoryTakedown {
        queue_public_flag(
            &state,
            "group_post",
            "rejected",
            screening.category.as_deref().unwrap_or("terrorism_extremism"),
            screening.statutory_basis.as_deref().unwrap_or(""),
            None,
        )?;
        return Err((
            StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS,
            "statutory_takedown".into(),
        ));
    }
    {
        let conn = lock_db(&state)?;
        if !db::group_exists(&conn, &id).map_err(db_err)? {
            return Err((StatusCode::NOT_FOUND, "group not found".into()));
        }
    }
    let post = GroupPost {
        id: db::new_id(),
        group_id: id,
        author_handle: req.author_handle,
        body: req.body,
        visibility: None,
    };
    {
        let conn = lock_db(&state)?;
        db::insert_group_post(&conn, &post, &screening.visibility).map_err(db_err)?;
    }
    if screening.action == PublicSurfaceAction::RestrictPublicVisibility {
        queue_public_flag(
            &state,
            "group_post",
            &post.id,
            screening.category.as_deref().unwrap_or("hate_speech_incitement"),
            screening.statutory_basis.as_deref().unwrap_or(""),
            Some(&post.author_handle),
        )?;
    }
    Ok((StatusCode::CREATED, Json(post)))
}

pub async fn list_group_posts(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<ViewerQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let conn = lock_db(&state)?;
    let items = db::list_group_posts(&conn, &id, q.viewer.as_deref()).map_err(db_err)?;
    Ok(Json(serde_json::json!({ "items": items, "total": items.len() })))
}

#[derive(Deserialize)]
pub struct CreateChat {
    pub name: String,
    pub founder: MemberPublic,
}

#[derive(Deserialize)]
pub struct AddChatMember {
    pub member: MemberPublic,
}

#[derive(Deserialize)]
pub struct SendChatMessage {
    pub sender_handle: String,
    pub epoch: i64,
    pub nonce_hex: String,
    pub ciphertext_hex: String,
    pub franking_tag_hex: String,
    pub sender_verifying_key_hex: String,
    pub sender_signature_hex: String,
}

pub async fn list_chats(State(state): State<AppState>) -> ApiResult<Json<serde_json::Value>> {
    let conn = lock_db(&state)?;
    let items = db::list_rooms(&conn).map_err(db_err)?;
    Ok(Json(serde_json::json!({ "items": items, "total": items.len() })))
}

pub async fn create_chat(
    State(state): State<AppState>,
    Json(req): Json<CreateChat>,
) -> ApiResult<(StatusCode, Json<ChatRoom>)> {
    let cap = state.cfg().legal_compliance.max_private_e2ee_group_size as i64;
    let room = ChatRoom {
        id: db::new_id(),
        name: req.name,
        founder_handle: req.founder.handle.clone(),
        epoch: 0,
        member_cap: cap,
        room_status: "active".into(),
        members: vec![req.founder.handle.clone()],
    };
    let conn = lock_db(&state)?;
    db::insert_room(&conn, &room).map_err(db_err)?;
    db::add_chat_member(
        &conn,
        &room.id,
        &req.founder.handle,
        &req.founder.verifying_key_hex,
        &req.founder.kem_public_hex,
        0,
    )
    .map_err(db_err)?;
    Ok((StatusCode::CREATED, Json(room)))
}

pub async fn add_chat_member(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<AddChatMember>,
) -> ApiResult<Json<ChatRoom>> {
    let conn = lock_db(&state)?;
    let mut room = db::get_room(&conn, &id)
        .map_err(db_err)?
        .ok_or((StatusCode::NOT_FOUND, "chat not found".into()))?;
    if room.room_status != "active" {
        return Err((StatusCode::FORBIDDEN, "room suspended under statutory order".into()));
    }
    let count = db::chat_member_count(&conn, &id).map_err(db_err)?;
    if count >= room.member_cap {
        return Err((StatusCode::BAD_REQUEST, "private E2EE group size cap reached".into()));
    }
    room.epoch += 1;
    db::set_room_epoch(&conn, &id, room.epoch).map_err(db_err)?;
    db::add_chat_member(
        &conn,
        &id,
        &req.member.handle,
        &req.member.verifying_key_hex,
        &req.member.kem_public_hex,
        room.epoch,
    )
    .map_err(db_err)?;
    let room = db::get_room(&conn, &id).map_err(db_err)?.unwrap();
    Ok(Json(room))
}

pub async fn kick_chat_member(
    State(state): State<AppState>,
    Path((id, handle)): Path<(String, String)>,
) -> ApiResult<Json<ChatRoom>> {
    let conn = lock_db(&state)?;
    let mut room = db::get_room(&conn, &id)
        .map_err(db_err)?
        .ok_or((StatusCode::NOT_FOUND, "chat not found".into()))?;
    let removed = db::remove_chat_member(&conn, &id, &handle).map_err(db_err)?;
    if removed == 0 {
        return Err((StatusCode::NOT_FOUND, "member not found".into()));
    }
    room.epoch += 1;
    db::set_room_epoch(&conn, &id, room.epoch).map_err(db_err)?;
    let room = db::get_room(&conn, &id).map_err(db_err)?.unwrap();
    Ok(Json(room))
}

pub async fn send_chat_message(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<SendChatMessage>,
) -> ApiResult<(StatusCode, Json<ChatMessageRecord>)> {
    let conn = lock_db(&state)?;
    let room = db::get_room(&conn, &id)
        .map_err(db_err)?
        .ok_or((StatusCode::NOT_FOUND, "chat not found".into()))?;
    if room.room_status != "active" {
        return Err((StatusCode::FORBIDDEN, "room suspended under statutory order".into()));
    }
    if req.epoch != room.epoch {
        return Err((StatusCode::CONFLICT, "epoch mismatch; rotate MLS keys".into()));
    }
    if !db::is_chat_member(&conn, &id, &req.sender_handle).map_err(db_err)? {
        return Err((StatusCode::FORBIDDEN, "sender is not a room member".into()));
    }
    let msg = ChatMessageRecord {
        id: db::new_id(),
        room_id: id.clone(),
        epoch: req.epoch,
        nonce_hex: req.nonce_hex,
        ciphertext_hex: req.ciphertext_hex,
        franking_tag_hex: req.franking_tag_hex,
        sender_verifying_key_hex: req.sender_verifying_key_hex,
        sender_signature_hex: req.sender_signature_hex,
        created_unix: db::now_unix() as i64,
    };
    db::insert_chat_message(&conn, &msg).map_err(db_err)?;
    drop(conn);
    state.publish_chat_event(&id, &msg);
    Ok((StatusCode::CREATED, Json(msg)))
}

pub async fn list_chat_messages(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let conn = lock_db(&state)?;
    let items = db::list_chat_messages(&conn, &id).map_err(db_err)?;
    Ok(Json(serde_json::json!({ "items": items, "total": items.len() })))
}

pub async fn chat_stream(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.subscribe_chat(&id);
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(payload) => Some(Ok(Event::default().event("message").data(payload))),
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[derive(Deserialize)]
pub struct FrankedReport {
    pub reporter_handle: String,
    pub room_id: String,
    pub message_id: String,
    pub category: String,
    pub revealed_plaintext: String,
    pub franking_key_hex: String,
}

pub async fn create_report(
    State(state): State<AppState>,
    Json(req): Json<FrankedReport>,
) -> ApiResult<(StatusCode, Json<ModerationReport>)> {
    let legal = &state.cfg().legal_compliance;
    if !legal.legal_categories.iter().any(|c| c == &req.category) {
        return Err((StatusCode::BAD_REQUEST, "category is not in the country statute list".into()));
    }
    let conn = lock_db(&state)?;
    if !db::is_chat_member(&conn, &req.room_id, &req.reporter_handle).map_err(db_err)? {
        return Err((StatusCode::FORBIDDEN, "only a room member may file a franked report".into()));
    }
    let msg = db::get_chat_message(&conn, &req.message_id)
        .map_err(db_err)?
        .ok_or((StatusCode::NOT_FOUND, "message not found".into()))?;
    if msg.room_id != req.room_id {
        return Err((StatusCode::BAD_REQUEST, "message does not belong to room".into()));
    }
    let key = hex::decode(&req.franking_key_hex)
        .map_err(|_| (StatusCode::BAD_REQUEST, "invalid franking key".into()))?;
    let metadata = franking_metadata(
        &msg.room_id,
        msg.epoch as u64,
        &msg.nonce_hex,
        &msg.ciphertext_hex,
    );
    verify_franking_tag(&key, &req.revealed_plaintext, &metadata, &msg.franking_tag_hex).map_err(
        |_| {
            (
                StatusCode::BAD_REQUEST,
                "franking verification failed".into(),
            )
        },
    )?;
    let report = ModerationReport {
        id: db::new_id(),
        report_kind: "franked_message".into(),
        category: req.category,
        statutory_basis: legal.statutory_framework.clone(),
        target_kind: "chat_message".into(),
        target_id: req.message_id.clone(),
        room_id: Some(req.room_id),
        message_id: Some(req.message_id),
        revealed_plaintext: Some(req.revealed_plaintext),
        verification_status: "verified".into(),
        visibility: VISIBILITY_AUTHOR_ONLY.into(),
        decision: None,
    };
    db::insert_report(&conn, &report, Some(&req.reporter_handle)).map_err(db_err)?;
    Ok((StatusCode::CREATED, Json(report)))
}

pub async fn list_reports(State(state): State<AppState>) -> ApiResult<Json<serde_json::Value>> {
    let conn = lock_db(&state)?;
    let items = db::list_reports(&conn).map_err(db_err)?;
    Ok(Json(serde_json::json!({ "items": items, "total": items.len() })))
}

#[derive(Deserialize)]
pub struct DecideBody {
    pub decision: String,
}

pub async fn decide_report(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<DecideBody>,
) -> ApiResult<Json<ModerationReport>> {
    let decision = ModerationDecision::parse(&req.decision)
        .map_err(|_| (StatusCode::BAD_REQUEST, "unknown statutory decision".into()))?;
    let conn = lock_db(&state)?;
    let report = db::get_report(&conn, &id)
        .map_err(db_err)?
        .ok_or((StatusCode::NOT_FOUND, "report not found".into()))?;
    if matches!(
        decision,
        ModerationDecision::StatutoryTakedown | ModerationDecision::SuspendRoomStatutory
    ) && !category_requires_takedown(&state.cfg().legal_compliance, &report.category)
        && report.category != "hate_speech_incitement"
    {
        // Hate incitement may still be taken down when a steward finds unlawful incitement.
    }
    if decision == ModerationDecision::StatutoryTakedown
        && !category_requires_takedown(&state.cfg().legal_compliance, &report.category)
        && report.category != "hate_speech_incitement"
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "statutory takedown is reserved for categories that statute requires to be removed".into(),
        ));
    }
    let visibility = visibility_after_decision(decision);
    match report.target_kind.as_str() {
        "marketplace" => {
            db::set_listing_visibility(&conn, &report.target_id, visibility).map_err(db_err)?;
        }
        "group" => {
            db::set_group_visibility(&conn, &report.target_id, visibility).map_err(db_err)?;
        }
        "group_post" => {
            db::set_post_visibility(&conn, &report.target_id, visibility).map_err(db_err)?;
        }
        "chat_message" => {
            if decision == ModerationDecision::SuspendRoomStatutory {
                if let Some(room_id) = &report.room_id {
                    db::set_room_status(&conn, room_id, "suspended_statutory").map_err(db_err)?;
                }
            }
        }
        _ => {}
    }
    db::decide_report(&conn, &id, decision.as_str(), visibility).map_err(db_err)?;
    let updated = db::get_report(&conn, &id).map_err(db_err)?.unwrap();
    Ok(Json(updated))
}

pub async fn transparency(State(state): State<AppState>) -> ApiResult<Json<serde_json::Value>> {
    let conn = lock_db(&state)?;
    let counts = db::transparency_counts(&conn).map_err(db_err)?;
    let legal = &state.cfg().legal_compliance;
    Ok(Json(serde_json::json!({
        "statutory_only": legal.statutory_only,
        "statutory_framework": legal.statutory_framework,
        "default_public_action": legal.default_public_action,
        "takedown_sla_hours": legal.takedown_sla_hours,
        "counts": counts
    })))
}

pub async fn legal_compliance(State(state): State<AppState>) -> Json<serde_json::Value> {
    let legal = &state.cfg().legal_compliance;
    Json(serde_json::json!({
        "statutory_only": legal.statutory_only,
        "default_public_action": legal.default_public_action,
        "statutory_framework": legal.statutory_framework,
        "legal_categories": legal.legal_categories,
        "statutory_takedown_categories": legal.statutory_takedown_categories,
        "max_private_e2ee_group_size": legal.max_private_e2ee_group_size,
        "takedown_sla_hours": legal.takedown_sla_hours
    }))
}

fn queue_public_flag(
    state: &AppState,
    target_kind: &str,
    target_id: &str,
    category: &str,
    statutory_basis: &str,
    reporter: Option<&str>,
) -> ApiResult<()> {
    let report = ModerationReport {
        id: db::new_id(),
        report_kind: "public_surface".into(),
        category: category.into(),
        statutory_basis: statutory_basis.into(),
        target_kind: target_kind.into(),
        target_id: target_id.into(),
        room_id: None,
        message_id: None,
        revealed_plaintext: None,
        verification_status: "screened".into(),
        visibility: if target_id == "rejected" {
            safety_moderation::VISIBILITY_STATUTORY_REMOVED.into()
        } else {
            VISIBILITY_AUTHOR_ONLY.into()
        },
        decision: None,
    };
    let conn = lock_db(state)?;
    db::insert_report(&conn, &report, reporter).map_err(db_err)?;
    Ok(())
}

impl AppState {
    pub fn subscribe_chat(&self, room_id: &str) -> broadcast::Receiver<String> {
        let mut map = self.chat_events.lock().expect("chat events");
        map.entry(room_id.to_string())
            .or_insert_with(|| broadcast::channel(64).0)
            .subscribe()
    }

    pub fn publish_chat_event(&self, room_id: &str, msg: &ChatMessageRecord) {
        let mut map = self.chat_events.lock().expect("chat events");
        let tx = map
            .entry(room_id.to_string())
            .or_insert_with(|| broadcast::channel(64).0);
        let _ = tx.send(serde_json::to_string(msg).unwrap_or_default());
    }
}

#[allow(dead_code)]
fn _visibility_public() -> &'static str {
    VISIBILITY_PUBLIC
}
