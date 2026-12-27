// SPDX-License-Identifier: AGPL-3.0-or-later
//! Embedded SQLite persistence. Schema stores no network addresses, dwell,
//! or behavioral telemetry. Chat rows keep ciphertext and franking tags only.

use rusqlite::{params, Connection, OptionalExtension};
use safety_moderation::{VISIBILITY_AUTHOR_ONLY, VISIBILITY_PUBLIC, VISIBILITY_STATUTORY_REMOVED};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn new_id() -> String {
    let mut bytes = [0u8; 16];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut bytes);
    hex::encode(bytes)
}

pub fn open_db(path: &str) -> rusqlite::Result<Connection> {
    let conn = if path == ":memory:" {
        Connection::open_in_memory()?
    } else {
        Connection::open(path)?
    };
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    migrate(&conn)?;
    seed_if_empty(&conn)?;
    seed_feed_if_empty(&conn)?;
    Ok(conn)
}

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_unix INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS marketplace_listings (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            body TEXT NOT NULL,
            category TEXT NOT NULL,
            region TEXT NOT NULL,
            price_label TEXT NOT NULL,
            seller_handle TEXT NOT NULL,
            listing_status TEXT NOT NULL,
            visibility TEXT NOT NULL,
            created_unix INTEGER NOT NULL,
            updated_unix INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS groups (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            description TEXT NOT NULL,
            region TEXT NOT NULL,
            topic TEXT NOT NULL,
            founder_handle TEXT NOT NULL,
            visibility TEXT NOT NULL,
            created_unix INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS group_members (
            group_id TEXT NOT NULL,
            member_handle TEXT NOT NULL,
            joined_unix INTEGER NOT NULL,
            PRIMARY KEY (group_id, member_handle)
        );
        CREATE TABLE IF NOT EXISTS group_posts (
            id TEXT PRIMARY KEY,
            group_id TEXT NOT NULL,
            author_handle TEXT NOT NULL,
            body TEXT NOT NULL,
            visibility TEXT NOT NULL,
            created_unix INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS chat_rooms (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            founder_handle TEXT NOT NULL,
            epoch INTEGER NOT NULL,
            member_cap INTEGER NOT NULL,
            room_status TEXT NOT NULL,
            created_unix INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS chat_members (
            room_id TEXT NOT NULL,
            member_handle TEXT NOT NULL,
            verifying_key_hex TEXT NOT NULL,
            kem_public_hex TEXT NOT NULL,
            joined_epoch INTEGER NOT NULL,
            PRIMARY KEY (room_id, member_handle)
        );
        CREATE TABLE IF NOT EXISTS chat_messages (
            id TEXT PRIMARY KEY,
            room_id TEXT NOT NULL,
            epoch INTEGER NOT NULL,
            nonce_hex TEXT NOT NULL,
            ciphertext_hex TEXT NOT NULL,
            franking_tag_hex TEXT NOT NULL,
            sender_verifying_key_hex TEXT NOT NULL,
            sender_signature_hex TEXT NOT NULL,
            created_unix INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS feed_posts (
            id TEXT PRIMARY KEY,
            author_handle TEXT NOT NULL,
            topics_json TEXT NOT NULL,
            summary TEXT NOT NULL,
            media_url TEXT,
            region TEXT NOT NULL,
            visibility TEXT NOT NULL,
            created_unix INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS moderation_reports (
            id TEXT PRIMARY KEY,
            report_kind TEXT NOT NULL,
            category TEXT NOT NULL,
            statutory_basis TEXT NOT NULL,
            target_kind TEXT NOT NULL,
            target_id TEXT NOT NULL,
            room_id TEXT,
            message_id TEXT,
            reporter_handle TEXT,
            revealed_plaintext TEXT,
            verification_status TEXT NOT NULL,
            visibility TEXT NOT NULL,
            decision TEXT,
            created_unix INTEGER NOT NULL,
            decided_unix INTEGER
        );
        "#,
    )?;
    let applied: Option<i64> = conn
        .query_row(
            "SELECT version FROM schema_migrations WHERE version = 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if applied.is_none() {
        conn.execute(
            "INSERT INTO schema_migrations (version, applied_unix) VALUES (1, ?1)",
            params![now_unix() as i64],
        )?;
    }
    Ok(())
}

fn seed_if_empty(conn: &Connection) -> rusqlite::Result<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM marketplace_listings", [], |r| r.get(0))?;
    if count > 0 {
        return Ok(());
    }
    let now = now_unix() as i64;
    conn.execute(
        "INSERT INTO marketplace_listings
         (id, title, body, category, region, price_label, seller_handle, listing_status, visibility, created_unix, updated_unix)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'available', ?8, ?9, ?9)",
        params![
            "listing-roof-rack",
            "Roof rack",
            "Alloy roof rack, good condition.",
            "auto",
            "WA-Perth",
            "AUD 120",
            "bob@social.au",
            VISIBILITY_PUBLIC,
            now
        ],
    )?;
    for (id, name, topic) in [
        ("group-gardening", "WA Gardening & Outdoors", "Gardening"),
        ("group-4wd", "Perth 4WD & Touring", "4WD"),
    ] {
        conn.execute(
            "INSERT INTO groups (id, name, description, region, topic, founder_handle, visibility, created_unix)
             VALUES (?1, ?2, ?3, 'WA-Perth', ?4, 'alice@social.au', ?5, ?6)",
            params![
                id,
                name,
                format!("{name} public group"),
                topic,
                VISIBILITY_PUBLIC,
                now
            ],
        )?;
        conn.execute(
            "INSERT INTO group_members (group_id, member_handle, joined_unix) VALUES (?1, 'alice@social.au', ?2)",
            params![id, now],
        )?;
    }
    Ok(())
}

fn seed_feed_if_empty(conn: &Connection) -> rusqlite::Result<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM feed_posts", [], |r| r.get(0))?;
    if count > 0 {
        return Ok(());
    }
    let now = now_unix() as i64;
    let seeds = [
        (
            "feed-coastal",
            "alice@social.au",
            r#"["coastal","photography"]"#,
            "Coastal morning in Mandurah. Photos cloaked on device.",
            Some("/api/v1/media/feed-coastal?cap=required"),
            "WA-Perth",
            now - 3600,
        ),
        (
            "feed-4wd",
            "perth-4wd@social.au",
            r#"["4wd","touring"]"#,
            "Sunday run to Dwellingup. Marketplace listing for a roof rack is up.",
            Some("/api/v1/media/feed-4wd?cap=required"),
            "WA-Perth",
            now - 1800,
        ),
        (
            "feed-garden",
            "alice@social.au",
            r#"["gardening","community"]"#,
            "Native seedlings ready for the Mandurah verge swap.",
            None,
            "WA-Perth",
            now - 900,
        ),
        (
            "feed-hidden",
            "carol@social.au",
            r#"["community"]"#,
            "Author-only statutory-risk note must never appear in public candidates.",
            None,
            "WA-Perth",
            now - 60,
        ),
    ];
    for (id, author, topics, summary, media, region, created) in seeds {
        let visibility = if id == "feed-hidden" {
            VISIBILITY_AUTHOR_ONLY
        } else {
            VISIBILITY_PUBLIC
        };
        conn.execute(
            "INSERT INTO feed_posts
             (id, author_handle, topics_json, summary, media_url, region, visibility, created_unix)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![id, author, topics, summary, media, region, visibility, created],
        )?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedCandidate {
    pub id: String,
    pub author: String,
    pub topics: Vec<String>,
    pub created_at: u64,
    pub summary: String,
    pub media_url: Option<String>,
    pub region: String,
    pub visibility: String,
}

pub fn list_public_feed_candidates(conn: &Connection) -> rusqlite::Result<Vec<FeedCandidate>> {
    let mut items = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT id, author_handle, topics_json, summary, media_url, region, created_unix
         FROM feed_posts
         WHERE visibility = ?1
         ORDER BY created_unix DESC",
    )?;
    let rows = stmt.query_map(params![VISIBILITY_PUBLIC], |row| {
        let topics_json: String = row.get(2)?;
        let topics = serde_json::from_str(&topics_json).unwrap_or_default();
        Ok(FeedCandidate {
            id: row.get(0)?,
            author: row.get(1)?,
            topics,
            created_at: row.get::<_, i64>(6)? as u64,
            summary: row.get(3)?,
            media_url: row.get(4)?,
            region: row.get(5)?,
            visibility: VISIBILITY_PUBLIC.into(),
        })
    })?;
    for row in rows {
        items.push(row?);
    }

    let mut post_stmt = conn.prepare(
        "SELECT p.id, p.author_handle, p.body, p.created_unix, g.topic, g.region
         FROM group_posts p
         JOIN groups g ON g.id = p.group_id
         WHERE p.visibility = ?1 AND g.visibility = ?1
         ORDER BY p.created_unix DESC",
    )?;
    let post_rows = post_stmt.query_map(params![VISIBILITY_PUBLIC], |row| {
        let topic: String = row.get(4)?;
        Ok(FeedCandidate {
            id: row.get(0)?,
            author: row.get(1)?,
            topics: vec![topic.to_ascii_lowercase()],
            created_at: row.get::<_, i64>(3)? as u64,
            summary: row.get(2)?,
            media_url: None,
            region: row.get(5)?,
            visibility: VISIBILITY_PUBLIC.into(),
        })
    })?;
    for row in post_rows {
        items.push(row?);
    }
    items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(items)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Listing {
    pub id: String,
    pub title: String,
    pub body: String,
    pub category: String,
    pub region: String,
    pub price_label: String,
    pub seller_handle: String,
    pub listing_status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupRecord {
    pub id: String,
    pub name: String,
    pub description: String,
    pub region: String,
    pub topic: String,
    pub founder_handle: String,
    pub member_count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupPost {
    pub id: String,
    pub group_id: String,
    pub author_handle: String,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRoom {
    pub id: String,
    pub name: String,
    pub founder_handle: String,
    pub epoch: i64,
    pub member_cap: i64,
    pub room_status: String,
    pub members: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessageRecord {
    pub id: String,
    pub room_id: String,
    pub epoch: i64,
    pub nonce_hex: String,
    pub ciphertext_hex: String,
    pub franking_tag_hex: String,
    pub sender_verifying_key_hex: String,
    pub sender_signature_hex: String,
    pub created_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModerationReport {
    pub id: String,
    pub report_kind: String,
    pub category: String,
    pub statutory_basis: String,
    pub target_kind: String,
    pub target_id: String,
    pub room_id: Option<String>,
    pub message_id: Option<String>,
    pub revealed_plaintext: Option<String>,
    pub verification_status: String,
    pub visibility: String,
    pub decision: Option<String>,
}

fn listing_from_row(row: &rusqlite::Row<'_>, include_visibility: bool) -> rusqlite::Result<Listing> {
    Ok(Listing {
        id: row.get(0)?,
        title: row.get(1)?,
        body: row.get(2)?,
        category: row.get(3)?,
        region: row.get(4)?,
        price_label: row.get(5)?,
        seller_handle: row.get(6)?,
        listing_status: row.get(7)?,
        visibility: if include_visibility {
            Some(row.get(8)?)
        } else {
            None
        },
    })
}

pub fn insert_listing(conn: &Connection, listing: &Listing, visibility: &str) -> rusqlite::Result<()> {
    let now = now_unix() as i64;
    conn.execute(
        "INSERT INTO marketplace_listings
         (id, title, body, category, region, price_label, seller_handle, listing_status, visibility, created_unix, updated_unix)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        params![
            listing.id,
            listing.title,
            listing.body,
            listing.category,
            listing.region,
            listing.price_label,
            listing.seller_handle,
            listing.listing_status,
            visibility,
            now
        ],
    )?;
    Ok(())
}

pub fn list_listings(
    conn: &Connection,
    category: Option<&str>,
    region: Option<&str>,
    viewer: Option<&str>,
) -> rusqlite::Result<Vec<Listing>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, body, category, region, price_label, seller_handle, listing_status, visibility
         FROM marketplace_listings
         WHERE listing_status != 'deleted'
           AND visibility != ?1
           AND (?2 IS NULL OR category = ?2)
           AND (?3 IS NULL OR region = ?3)
           AND (visibility = ?4 OR (?5 IS NOT NULL AND seller_handle = ?5 AND visibility = ?6))
         ORDER BY created_unix DESC",
    )?;
    let rows = stmt.query_map(
        params![
            VISIBILITY_STATUTORY_REMOVED,
            category,
            region,
            VISIBILITY_PUBLIC,
            viewer,
            VISIBILITY_AUTHOR_ONLY
        ],
        |row| listing_from_row(row, false),
    )?;
    rows.collect()
}

#[allow(dead_code)]
pub fn get_listing(conn: &Connection, id: &str) -> rusqlite::Result<Option<(Listing, String)>> {
    conn.query_row(
        "SELECT id, title, body, category, region, price_label, seller_handle, listing_status, visibility
         FROM marketplace_listings WHERE id = ?1",
        params![id],
        |row| Ok((listing_from_row(row, false)?, row.get(8)?)),
    )
    .optional()
}

pub fn update_listing_status(conn: &Connection, id: &str, status: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE marketplace_listings SET listing_status = ?1, updated_unix = ?2 WHERE id = ?3 AND visibility != ?4",
        params![status, now_unix() as i64, id, VISIBILITY_STATUTORY_REMOVED],
    )
}

pub fn set_listing_visibility(conn: &Connection, id: &str, visibility: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE marketplace_listings SET visibility = ?1, updated_unix = ?2 WHERE id = ?3",
        params![visibility, now_unix() as i64, id],
    )
}

pub fn delete_listing(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE marketplace_listings SET listing_status = 'deleted', updated_unix = ?1 WHERE id = ?2",
        params![now_unix() as i64, id],
    )
}

pub fn insert_group(conn: &Connection, group: &GroupRecord, visibility: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO groups (id, name, description, region, topic, founder_handle, visibility, created_unix)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            group.id,
            group.name,
            group.description,
            group.region,
            group.topic,
            group.founder_handle,
            visibility,
            now_unix() as i64
        ],
    )?;
    conn.execute(
        "INSERT INTO group_members (group_id, member_handle, joined_unix) VALUES (?1, ?2, ?3)",
        params![group.id, group.founder_handle, now_unix() as i64],
    )?;
    Ok(())
}

pub fn list_groups(conn: &Connection, viewer: Option<&str>) -> rusqlite::Result<Vec<GroupRecord>> {
    let mut stmt = conn.prepare(
        "SELECT g.id, g.name, g.description, g.region, g.topic, g.founder_handle,
                (SELECT COUNT(*) FROM group_members m WHERE m.group_id = g.id),
                g.visibility
         FROM groups g
         WHERE g.visibility != ?1
           AND (g.visibility = ?2 OR (?3 IS NOT NULL AND g.founder_handle = ?3 AND g.visibility = ?4))
         ORDER BY g.created_unix DESC",
    )?;
    let rows = stmt.query_map(
        params![
            VISIBILITY_STATUTORY_REMOVED,
            VISIBILITY_PUBLIC,
            viewer,
            VISIBILITY_AUTHOR_ONLY
        ],
        |row| {
            Ok(GroupRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                region: row.get(3)?,
                topic: row.get(4)?,
                founder_handle: row.get(5)?,
                member_count: row.get(6)?,
                visibility: None,
            })
        },
    )?;
    rows.collect()
}

pub fn group_exists(conn: &Connection, id: &str) -> rusqlite::Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM groups WHERE id = ?1 AND visibility != ?2",
        params![id, VISIBILITY_STATUTORY_REMOVED],
        |r| r.get(0),
    )?;
    Ok(count > 0)
}

pub fn join_group(conn: &Connection, group_id: &str, handle: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO group_members (group_id, member_handle, joined_unix) VALUES (?1, ?2, ?3)",
        params![group_id, handle, now_unix() as i64],
    )?;
    Ok(())
}

pub fn leave_group(conn: &Connection, group_id: &str, handle: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM group_members WHERE group_id = ?1 AND member_handle = ?2",
        params![group_id, handle],
    )
}

pub fn insert_group_post(conn: &Connection, post: &GroupPost, visibility: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO group_posts (id, group_id, author_handle, body, visibility, created_unix)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            post.id,
            post.group_id,
            post.author_handle,
            post.body,
            visibility,
            now_unix() as i64
        ],
    )?;
    Ok(())
}

pub fn list_group_posts(
    conn: &Connection,
    group_id: &str,
    viewer: Option<&str>,
) -> rusqlite::Result<Vec<GroupPost>> {
    let mut stmt = conn.prepare(
        "SELECT id, group_id, author_handle, body, visibility
         FROM group_posts
         WHERE group_id = ?1
           AND visibility != ?2
           AND (visibility = ?3 OR (?4 IS NOT NULL AND author_handle = ?4 AND visibility = ?5))
         ORDER BY created_unix ASC",
    )?;
    let rows = stmt.query_map(
        params![
            group_id,
            VISIBILITY_STATUTORY_REMOVED,
            VISIBILITY_PUBLIC,
            viewer,
            VISIBILITY_AUTHOR_ONLY
        ],
        |row| {
            Ok(GroupPost {
                id: row.get(0)?,
                group_id: row.get(1)?,
                author_handle: row.get(2)?,
                body: row.get(3)?,
                visibility: None,
            })
        },
    )?;
    rows.collect()
}

pub fn set_group_visibility(conn: &Connection, id: &str, visibility: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE groups SET visibility = ?1 WHERE id = ?2",
        params![visibility, id],
    )
}

pub fn set_post_visibility(conn: &Connection, id: &str, visibility: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE group_posts SET visibility = ?1 WHERE id = ?2",
        params![visibility, id],
    )
}

pub fn insert_room(conn: &Connection, room: &ChatRoom) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO chat_rooms (id, name, founder_handle, epoch, member_cap, room_status, created_unix)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            room.id,
            room.name,
            room.founder_handle,
            room.epoch,
            room.member_cap,
            room.room_status,
            now_unix() as i64
        ],
    )?;
    Ok(())
}

pub fn add_chat_member(
    conn: &Connection,
    room_id: &str,
    handle: &str,
    verifying_key_hex: &str,
    kem_public_hex: &str,
    epoch: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO chat_members
         (room_id, member_handle, verifying_key_hex, kem_public_hex, joined_epoch)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![room_id, handle, verifying_key_hex, kem_public_hex, epoch],
    )?;
    Ok(())
}

pub fn set_room_epoch(conn: &Connection, room_id: &str, epoch: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE chat_rooms SET epoch = ?1 WHERE id = ?2",
        params![epoch, room_id],
    )?;
    Ok(())
}

pub fn set_room_status(conn: &Connection, room_id: &str, status: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE chat_rooms SET room_status = ?1 WHERE id = ?2",
        params![status, room_id],
    )?;
    Ok(())
}

pub fn remove_chat_member(conn: &Connection, room_id: &str, handle: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM chat_members WHERE room_id = ?1 AND member_handle = ?2",
        params![room_id, handle],
    )
}

pub fn chat_member_count(conn: &Connection, room_id: &str) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM chat_members WHERE room_id = ?1",
        params![room_id],
        |r| r.get(0),
    )
}

pub fn is_chat_member(conn: &Connection, room_id: &str, handle: &str) -> rusqlite::Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM chat_members WHERE room_id = ?1 AND member_handle = ?2",
        params![room_id, handle],
        |r| r.get(0),
    )?;
    Ok(count > 0)
}

pub fn get_room(conn: &Connection, room_id: &str) -> rusqlite::Result<Option<ChatRoom>> {
    let room = conn
        .query_row(
            "SELECT id, name, founder_handle, epoch, member_cap, room_status FROM chat_rooms WHERE id = ?1",
            params![room_id],
            |row| {
                Ok(ChatRoom {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    founder_handle: row.get(2)?,
                    epoch: row.get(3)?,
                    member_cap: row.get(4)?,
                    room_status: row.get(5)?,
                    members: vec![],
                })
            },
        )
        .optional()?;
    if let Some(mut room) = room {
        room.members = list_chat_members(conn, room_id)?;
        Ok(Some(room))
    } else {
        Ok(None)
    }
}

pub fn list_rooms(conn: &Connection) -> rusqlite::Result<Vec<ChatRoom>> {
    let mut stmt = conn.prepare(
        "SELECT id FROM chat_rooms WHERE room_status != 'suspended_statutory' ORDER BY created_unix DESC",
    )?;
    let ids: Vec<String> = stmt
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut rooms = Vec::new();
    for id in ids {
        if let Some(room) = get_room(conn, &id)? {
            rooms.push(room);
        }
    }
    Ok(rooms)
}

fn list_chat_members(conn: &Connection, room_id: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT member_handle FROM chat_members WHERE room_id = ?1 ORDER BY member_handle")?;
    let rows = stmt.query_map(params![room_id], |row| row.get(0))?;
    rows.collect()
}

pub fn insert_chat_message(conn: &Connection, msg: &ChatMessageRecord) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO chat_messages
         (id, room_id, epoch, nonce_hex, ciphertext_hex, franking_tag_hex, sender_verifying_key_hex, sender_signature_hex, created_unix)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            msg.id,
            msg.room_id,
            msg.epoch,
            msg.nonce_hex,
            msg.ciphertext_hex,
            msg.franking_tag_hex,
            msg.sender_verifying_key_hex,
            msg.sender_signature_hex,
            msg.created_unix
        ],
    )?;
    Ok(())
}

pub fn list_chat_messages(conn: &Connection, room_id: &str) -> rusqlite::Result<Vec<ChatMessageRecord>> {
    let mut stmt = conn.prepare(
        "SELECT id, room_id, epoch, nonce_hex, ciphertext_hex, franking_tag_hex,
                sender_verifying_key_hex, sender_signature_hex, created_unix
         FROM chat_messages WHERE room_id = ?1 ORDER BY created_unix ASC",
    )?;
    let rows = stmt.query_map(params![room_id], |row| {
        Ok(ChatMessageRecord {
            id: row.get(0)?,
            room_id: row.get(1)?,
            epoch: row.get(2)?,
            nonce_hex: row.get(3)?,
            ciphertext_hex: row.get(4)?,
            franking_tag_hex: row.get(5)?,
            sender_verifying_key_hex: row.get(6)?,
            sender_signature_hex: row.get(7)?,
            created_unix: row.get(8)?,
        })
    })?;
    rows.collect()
}

pub fn get_chat_message(conn: &Connection, id: &str) -> rusqlite::Result<Option<ChatMessageRecord>> {
    conn.query_row(
        "SELECT id, room_id, epoch, nonce_hex, ciphertext_hex, franking_tag_hex,
                sender_verifying_key_hex, sender_signature_hex, created_unix
         FROM chat_messages WHERE id = ?1",
        params![id],
        |row| {
            Ok(ChatMessageRecord {
                id: row.get(0)?,
                room_id: row.get(1)?,
                epoch: row.get(2)?,
                nonce_hex: row.get(3)?,
                ciphertext_hex: row.get(4)?,
                franking_tag_hex: row.get(5)?,
                sender_verifying_key_hex: row.get(6)?,
                sender_signature_hex: row.get(7)?,
                created_unix: row.get(8)?,
            })
        },
    )
    .optional()
}

pub fn insert_report(conn: &Connection, report: &ModerationReport, reporter: Option<&str>) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO moderation_reports
         (id, report_kind, category, statutory_basis, target_kind, target_id, room_id, message_id,
          reporter_handle, revealed_plaintext, verification_status, visibility, decision, created_unix, decided_unix)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, NULL)",
        params![
            report.id,
            report.report_kind,
            report.category,
            report.statutory_basis,
            report.target_kind,
            report.target_id,
            report.room_id,
            report.message_id,
            reporter,
            report.revealed_plaintext,
            report.verification_status,
            report.visibility,
            report.decision,
            now_unix() as i64
        ],
    )?;
    Ok(())
}

pub fn list_reports(conn: &Connection) -> rusqlite::Result<Vec<ModerationReport>> {
    let mut stmt = conn.prepare(
        "SELECT id, report_kind, category, statutory_basis, target_kind, target_id, room_id, message_id,
                revealed_plaintext, verification_status, visibility, decision
         FROM moderation_reports ORDER BY created_unix DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(ModerationReport {
            id: row.get(0)?,
            report_kind: row.get(1)?,
            category: row.get(2)?,
            statutory_basis: row.get(3)?,
            target_kind: row.get(4)?,
            target_id: row.get(5)?,
            room_id: row.get(6)?,
            message_id: row.get(7)?,
            revealed_plaintext: row.get(8)?,
            verification_status: row.get(9)?,
            visibility: row.get(10)?,
            decision: row.get(11)?,
        })
    })?;
    rows.collect()
}

pub fn get_report(conn: &Connection, id: &str) -> rusqlite::Result<Option<ModerationReport>> {
    conn.query_row(
        "SELECT id, report_kind, category, statutory_basis, target_kind, target_id, room_id, message_id,
                revealed_plaintext, verification_status, visibility, decision
         FROM moderation_reports WHERE id = ?1",
        params![id],
        |row| {
            Ok(ModerationReport {
                id: row.get(0)?,
                report_kind: row.get(1)?,
                category: row.get(2)?,
                statutory_basis: row.get(3)?,
                target_kind: row.get(4)?,
                target_id: row.get(5)?,
                room_id: row.get(6)?,
                message_id: row.get(7)?,
                revealed_plaintext: row.get(8)?,
                verification_status: row.get(9)?,
                visibility: row.get(10)?,
                decision: row.get(11)?,
            })
        },
    )
    .optional()
}

pub fn decide_report(
    conn: &Connection,
    id: &str,
    decision: &str,
    visibility: &str,
) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE moderation_reports SET decision = ?1, visibility = ?2, decided_unix = ?3 WHERE id = ?4",
        params![decision, visibility, now_unix() as i64, id],
    )
}

pub fn transparency_counts(conn: &Connection) -> rusqlite::Result<serde_json::Value> {
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM moderation_reports", [], |r| r.get(0))?;
    let dismissed: i64 = conn.query_row(
        "SELECT COUNT(*) FROM moderation_reports WHERE decision = 'dismiss'",
        [],
        |r| r.get(0),
    )?;
    let restricted: i64 = conn.query_row(
        "SELECT COUNT(*) FROM moderation_reports WHERE decision = 'restrict_public_visibility' OR (decision IS NULL AND visibility = ?1)",
        params![VISIBILITY_AUTHOR_ONLY],
        |r| r.get(0),
    )?;
    let takedowns: i64 = conn.query_row(
        "SELECT COUNT(*) FROM moderation_reports WHERE decision = 'statutory_takedown'",
        [],
        |r| r.get(0),
    )?;
    let suspended: i64 = conn.query_row(
        "SELECT COUNT(*) FROM moderation_reports WHERE decision = 'suspend_room_statutory'",
        [],
        |r| r.get(0),
    )?;
    Ok(serde_json::json!({
        "reports_received": total,
        "dismissed": dismissed,
        "restrict_public_visibility": restricted,
        "statutory_takedown": takedowns,
        "suspend_room_statutory": suspended
    }))
}
