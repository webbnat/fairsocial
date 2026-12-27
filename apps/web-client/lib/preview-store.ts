import { createHmac, randomBytes } from "node:crypto";
import type { Actor } from "./session";

type Visibility = "public" | "author_only" | "statutory_removed";

type Listing = {
  id: string;
  title: string;
  body: string;
  category: string;
  region: string;
  price_label: string;
  seller_handle: string;
  seller_name: string;
  listing_status: string;
  visibility: Visibility;
};

type Group = {
  id: string;
  name: string;
  description: string;
  region: string;
  topic: string;
  founder_handle: string;
  members: string[];
  visibility: Visibility;
};

type Post = {
  id: string;
  group_id: string;
  author_handle: string;
  author_name: string;
  body: string;
  visibility: Visibility;
};

type Room = {
  id: string;
  name: string;
  founder_handle: string;
  epoch: number;
  member_cap: number;
  room_status: string;
  members: string[];
  member_names: Record<string, string>;
};

type ChatMessage = {
  id: string;
  room_id: string;
  epoch: number;
  nonce_hex: string;
  ciphertext_hex: string;
  franking_tag_hex: string;
  sender_verifying_key_hex: string;
  sender_signature_hex: string;
  created_unix: number;
};

type Report = {
  id: string;
  report_kind: string;
  category: string;
  statutory_basis: string;
  target_kind: string;
  target_id: string;
  room_id: string | null;
  message_id: string | null;
  revealed_plaintext: string | null;
  verification_status: string;
  visibility: string;
  decision: string | null;
};

type Store = {
  listings: Listing[];
  groups: Group[];
  posts: Post[];
  rooms: Room[];
  messages: ChatMessage[];
  reports: Report[];
  listeners: Map<string, Set<(payload: string) => void>>;
  rate: Map<string, number[]>;
};

const LIMITS = {
  listings: 200,
  groups: 80,
  posts: 400,
  rooms: 40,
  messages: 2000,
  reports: 400,
  listenersPerRoom: 8,
  listenersTotal: 40,
  bodyBytes: 32_768,
  text: 2_000,
  requestsPerMinute: 90,
};

const LEGAL = {
  statutory_only: true,
  default_public_action: "restrict_public_visibility",
  statutory_framework: "Australian Online Safety Act 2021 (eSafety) and Criminal Code Act 1995",
  legal_categories: [
    "terrorism_extremism",
    "hate_speech_incitement",
    "csam_exploitation",
    "violent_threats",
    "fraud_scams",
  ],
  statutory_takedown_categories: ["terrorism_extremism", "csam_exploitation", "violent_threats"],
  max_private_e2ee_group_size: 256,
  takedown_sla_hours: 24,
};

const RULES: { category: string; needles: string[]; takedown: boolean }[] = [
  {
    category: "terrorism_extremism",
    needles: ["fs_statute:terrorism_extremism", "recruiting for a terrorist organization"],
    takedown: true,
  },
  { category: "csam_exploitation", needles: ["fs_statute:csam_exploitation"], takedown: true },
  { category: "violent_threats", needles: ["fs_statute:violent_threats", "i will kill you"], takedown: true },
  {
    category: "hate_speech_incitement",
    needles: ["fs_statute:hate_speech_incitement", "incite hatred against a protected group"],
    takedown: false,
  },
  { category: "fraud_scams", needles: ["fs_statute:fraud_scams"], takedown: false },
];

function id() {
  return randomBytes(8).toString("hex");
}

function clip(value: unknown, max = LIMITS.text): string {
  return String(value ?? "").slice(0, max);
}

function screen(text: string): { action: "allow" | "restrict" | "takedown"; category?: string; visibility: Visibility } {
  const hay = text.toLowerCase();
  for (const rule of RULES) {
    if (rule.needles.some((n) => hay.includes(n))) {
      if (rule.takedown) return { action: "takedown", category: rule.category, visibility: "statutory_removed" };
      return { action: "restrict", category: rule.category, visibility: "author_only" };
    }
  }
  return { action: "allow", visibility: "public" };
}

function visibleTo(visibility: Visibility, owner: string, viewer: string) {
  if (visibility === "statutory_removed") return false;
  if (visibility === "public") return true;
  return viewer === owner;
}

function seed(): Store {
  return {
    listings: [
      {
        id: "listing-roof-rack",
        title: "Roof rack",
        body: "Alloy roof rack, good condition.",
        category: "auto",
        region: "WA-Perth",
        price_label: "AUD 120",
        seller_handle: "bob@social.au",
        seller_name: "Bob",
        listing_status: "available",
        visibility: "public",
      },
    ],
    groups: [
      {
        id: "group-gardening",
        name: "WA Gardening & Outdoors",
        description: "WA Gardening & Outdoors public group",
        region: "WA-Perth",
        topic: "Gardening",
        founder_handle: "alice@social.au",
        members: ["alice@social.au"],
        visibility: "public",
      },
      {
        id: "group-4wd",
        name: "Perth 4WD & Touring",
        description: "Perth 4WD & Touring public group",
        region: "WA-Perth",
        topic: "4WD",
        founder_handle: "alice@social.au",
        members: ["alice@social.au"],
        visibility: "public",
      },
    ],
    posts: [],
    rooms: [],
    messages: [],
    reports: [],
    listeners: new Map(),
    rate: new Map(),
  };
}

const globalStore = globalThis as unknown as { fairsocialPreview?: Store };

function store(): Store {
  globalStore.fairsocialPreview ??= seed();
  return globalStore.fairsocialPreview;
}

function json(data: unknown, status = 200) {
  return Response.json(data, {
    status,
    headers: { "cache-control": "private, no-store" },
  });
}

function text(message: string, status: number) {
  return new Response(message, { status, headers: { "cache-control": "private, no-store" } });
}

function publicListing(item: Listing) {
  return {
    id: item.id,
    title: item.title,
    body: item.body,
    category: item.category,
    region: item.region,
    price_label: item.price_label,
    seller_handle: item.seller_name,
    listing_status: item.listing_status,
  };
}

function publicGroup(item: Group, viewer: string) {
  return {
    id: item.id,
    name: item.name,
    description: item.description,
    region: item.region,
    topic: item.topic,
    founder_handle: item.founder_handle === viewer ? "You" : "Member",
    member_count: item.members.length,
    joined: item.members.includes(viewer),
  };
}

function publicRoom(item: Room) {
  return {
    id: item.id,
    name: item.name,
    epoch: item.epoch,
    member_cap: item.member_cap,
    room_status: item.room_status,
    members: item.members.map((handle) => item.member_names[handle] ?? "Member"),
  };
}

function queueFlag(kind: string, targetId: string, category: string, visibility: string) {
  const db = store();
  if (db.reports.length >= LIMITS.reports) return;
  db.reports.unshift({
    id: id(),
    report_kind: "public_surface",
    category,
    statutory_basis: LEGAL.statutory_framework,
    target_kind: kind,
    target_id: targetId,
    room_id: null,
    message_id: null,
    revealed_plaintext: null,
    verification_status: "screened",
    visibility,
    decision: null,
  });
}

function allowRate(handle: string) {
  const now = Date.now();
  const windowStart = now - 60_000;
  const hits = (store().rate.get(handle) ?? []).filter((t) => t > windowStart);
  if (hits.length >= LIMITS.requestsPerMinute) return false;
  hits.push(now);
  store().rate.set(handle, hits);
  return true;
}

function listenerCount() {
  let total = 0;
  for (const set of store().listeners.values()) total += set.size;
  return total;
}

export function roomForMember(roomId: string, handle: string) {
  const room = store().rooms.find((item) => item.id === roomId);
  if (!room || room.room_status === "suspended_statutory") return null;
  if (!room.members.includes(handle)) return null;
  return room;
}

export function subscribeRoom(roomId: string, listener: (payload: string) => void) {
  const db = store();
  const set = db.listeners.get(roomId) ?? new Set();
  if (set.size >= LIMITS.listenersPerRoom || listenerCount() >= LIMITS.listenersTotal) {
    return null;
  }
  set.add(listener);
  db.listeners.set(roomId, set);
  return () => set.delete(listener);
}

async function readJson(request: Request): Promise<Record<string, unknown> | Response> {
  const length = Number(request.headers.get("content-length") ?? "0");
  if (length > LIMITS.bodyBytes) return text("payload too large", 413);
  const raw = await request.text();
  if (raw.length > LIMITS.bodyBytes) return text("payload too large", 413);
  if (raw.trim() === "") return {};
  try {
    const parsed = JSON.parse(raw) as unknown;
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return text("invalid json", 400);
    return parsed as Record<string, unknown>;
  } catch {
    return text("invalid json", 400);
  }
}

export async function handlePreviewApi(request: Request, slug: string[], actor: Actor): Promise<Response> {
  if (!allowRate(actor.handle)) return text("too many requests", 429);

  const url = new URL(request.url);
  const method = request.method.toUpperCase();
  const path = slug.join("/");
  const viewer = actor.handle;
  const db = store();

  if (path === "me" && method === "GET") {
    return json({ display_name: actor.displayName, steward: actor.steward });
  }

  if (path === "feed" && method === "GET") {
    return json({
      total_items: 2,
      ordered_items: [
        { attributed_to: "Alice", content: "Coastal morning in Mandurah. Photos cloaked on device." },
        { attributed_to: "Perth 4WD", content: "Sunday run to Dwellingup. Marketplace listing for a roof rack is up." },
      ],
    });
  }

  if (path === "feed/candidates" && method === "GET") {
    const now = Math.floor(Date.now() / 1000);
    const items = [
      {
        id: "feed-garden",
        author: "alice@social.au",
        topics: ["gardening", "community"],
        created_at: now - 900,
        summary: "Native seedlings ready for the Mandurah verge swap.",
        media_url: null,
        region: "WA-Perth",
        visibility: "public",
      },
      {
        id: "feed-4wd",
        author: "perth-4wd@social.au",
        topics: ["4wd", "touring"],
        created_at: now - 1800,
        summary: "Sunday run to Dwellingup. Marketplace listing for a roof rack is up.",
        media_url: "/api/v1/media/feed-4wd?cap=required",
        region: "WA-Perth",
        visibility: "public",
      },
      {
        id: "feed-coastal",
        author: "alice@social.au",
        topics: ["coastal", "photography"],
        created_at: now - 3600,
        summary: "Coastal morning in Mandurah. Photos cloaked on device.",
        media_url: "/api/v1/media/feed-coastal?cap=required",
        region: "WA-Perth",
        visibility: "public",
      },
      ...db.posts
        .filter((post) => post.visibility === "public")
        .map((post) => ({
          id: post.id,
          author: post.author_handle,
          topics: ["community"],
          created_at: now,
          summary: post.body,
          media_url: null,
          region: "WA-Perth",
          visibility: "public" as const,
        })),
    ];
    return json({ items, total: items.length, media_embedded: false });
  }

  if (path === "marketplace" && method === "GET") {
    const category = url.searchParams.get("category");
    const region = url.searchParams.get("region");
    const items = db.listings
      .filter((item) => item.listing_status !== "deleted")
      .filter((item) => visibleTo(item.visibility, item.seller_handle, viewer))
      .filter((item) => !category || item.category === category)
      .filter((item) => !region || item.region === region)
      .map(publicListing);
    return json({ items, total: items.length });
  }

  if (path === "marketplace" && method === "POST") {
    if (db.listings.length >= LIMITS.listings) return text("listing limit reached", 429);
    const body = await readJson(request);
    if (body instanceof Response) return body;
    const title = clip(body.title, 120);
    const listingBody = clip(body.body);
    const screened = screen(`${title} ${listingBody}`);
    if (screened.action === "takedown") {
      queueFlag("marketplace", "rejected", screened.category ?? "terrorism_extremism", "statutory_removed");
      return text("statutory_takedown", 451);
    }
    const listing: Listing = {
      id: id(),
      title,
      body: listingBody,
      category: clip(body.category, 40),
      region: clip(body.region, 40),
      price_label: clip(body.price_label, 40),
      seller_handle: actor.handle,
      seller_name: actor.displayName,
      listing_status: "available",
      visibility: screened.visibility,
    };
    db.listings.unshift(listing);
    if (screened.action === "restrict") {
      queueFlag("marketplace", listing.id, screened.category ?? "hate_speech_incitement", "author_only");
    }
    return json(publicListing(listing), 201);
  }

  if (slug[0] === "marketplace" && slug[1] && method === "PATCH") {
    const body = await readJson(request);
    if (body instanceof Response) return body;
    const listing = db.listings.find((item) => item.id === slug[1]);
    if (!listing) return text("listing not found", 404);
    if (listing.seller_handle !== actor.handle) return text("forbidden", 403);
    const status = clip(body.listing_status, 20);
    if (status !== "available" && status !== "sold") return text("invalid status", 400);
    listing.listing_status = status;
    return json({ id: listing.id, listing_status: listing.listing_status });
  }

  if (slug[0] === "marketplace" && slug[1] && method === "DELETE") {
    const listing = db.listings.find((item) => item.id === slug[1]);
    if (!listing) return text("listing not found", 404);
    if (listing.seller_handle !== actor.handle) return text("forbidden", 403);
    listing.listing_status = "deleted";
    return new Response(null, { status: 204, headers: { "cache-control": "private, no-store" } });
  }

  if (path === "groups" && method === "GET") {
    const items = db.groups
      .filter((g) => visibleTo(g.visibility, g.founder_handle, viewer))
      .map((g) => publicGroup(g, viewer));
    return json({ items, total: items.length });
  }

  if (path === "groups" && method === "POST") {
    if (db.groups.length >= LIMITS.groups) return text("group limit reached", 429);
    const body = await readJson(request);
    if (body instanceof Response) return body;
    const name = clip(body.name, 80);
    const description = clip(body.description);
    const screened = screen(`${name} ${description}`);
    if (screened.action === "takedown") {
      queueFlag("group", "rejected", screened.category ?? "terrorism_extremism", "statutory_removed");
      return text("statutory_takedown", 451);
    }
    const group: Group = {
      id: id(),
      name,
      description,
      region: clip(body.region, 40),
      topic: clip(body.topic, 40),
      founder_handle: actor.handle,
      members: [actor.handle],
      visibility: screened.visibility,
    };
    db.groups.unshift(group);
    if (screened.action === "restrict") {
      queueFlag("group", group.id, screened.category ?? "hate_speech_incitement", "author_only");
    }
    return json(publicGroup(group, actor.handle), 201);
  }

  if (slug[0] === "groups" && slug[2] === "join" && method === "POST") {
    const group = db.groups.find((g) => g.id === slug[1]);
    if (!group) return text("group not found", 404);
    if (!group.members.includes(actor.handle)) group.members.push(actor.handle);
    return json({ joined: true, group_id: group.id });
  }

  if (slug[0] === "groups" && slug[2] === "leave" && method === "POST") {
    const group = db.groups.find((g) => g.id === slug[1]);
    if (!group) return text("group not found", 404);
    group.members = group.members.filter((m) => m !== actor.handle);
    return json({ left: true, group_id: group.id });
  }

  if (slug[0] === "groups" && slug[2] === "posts" && method === "GET") {
    const items = db.posts
      .filter((p) => p.group_id === slug[1] && visibleTo(p.visibility, p.author_handle, viewer))
      .map((p) => ({ id: p.id, group_id: p.group_id, author_handle: p.author_name, body: p.body }));
    return json({ items, total: items.length });
  }

  if (slug[0] === "groups" && slug[2] === "posts" && method === "POST") {
    const group = db.groups.find((g) => g.id === slug[1]);
    if (!group) return text("group not found", 404);
    if (!group.members.includes(actor.handle)) return text("forbidden", 403);
    if (db.posts.length >= LIMITS.posts) return text("post limit reached", 429);
    const body = await readJson(request);
    if (body instanceof Response) return body;
    const postBody = clip(body.body);
    const screened = screen(postBody);
    if (screened.action === "takedown") {
      queueFlag("group_post", "rejected", screened.category ?? "terrorism_extremism", "statutory_removed");
      return text("statutory_takedown", 451);
    }
    const post: Post = {
      id: id(),
      group_id: slug[1],
      author_handle: actor.handle,
      author_name: actor.displayName,
      body: postBody,
      visibility: screened.visibility,
    };
    db.posts.push(post);
    if (screened.action === "restrict") {
      queueFlag("group_post", post.id, screened.category ?? "hate_speech_incitement", "author_only");
    }
    return json({ id: post.id, group_id: post.group_id, author_handle: post.author_name, body: post.body }, 201);
  }

  if (path === "chats" && method === "GET") {
    const items = db.rooms
      .filter((r) => r.room_status !== "suspended_statutory" && r.members.includes(actor.handle))
      .map(publicRoom);
    return json({ items, total: items.length });
  }

  if (path === "chats" && method === "POST") {
    if (db.rooms.length >= LIMITS.rooms) return text("chat limit reached", 429);
    const body = await readJson(request);
    if (body instanceof Response) return body;
    const room: Room = {
      id: id(),
      name: clip(body.name, 80) || "Group chat",
      founder_handle: actor.handle,
      epoch: 0,
      member_cap: LEGAL.max_private_e2ee_group_size,
      room_status: "active",
      members: [actor.handle],
      member_names: { [actor.handle]: actor.displayName },
    };
    db.rooms.unshift(room);
    return json(publicRoom(room), 201);
  }

  if (slug[0] === "chats" && slug[2] === "members" && slug.length === 3 && method === "POST") {
    const room = roomForMember(slug[1], actor.handle);
    if (!room) return text("chat not found", 404);
    const body = await readJson(request);
    if (body instanceof Response) return body;
    const member = body.member && typeof body.member === "object" ? (body.member as Record<string, unknown>) : {};
    const handle = clip(member.handle, 80);
    if (!handle) return text("member handle required", 400);
    if (room.members.length >= room.member_cap) return text("private E2EE group size cap reached", 400);
    if (!room.members.includes(handle)) {
      room.members.push(handle);
      room.member_names[handle] = handle;
    }
    room.epoch += 1;
    return json(publicRoom(room));
  }

  if (slug[0] === "chats" && slug[2] === "members" && slug[3] && method === "DELETE") {
    const room = roomForMember(slug[1], actor.handle);
    if (!room) return text("chat not found", 404);
    const handle = decodeURIComponent(slug[3]);
    if (handle === room.founder_handle) return text("cannot remove the founder", 400);
    room.members = room.members.filter((m) => m !== handle);
    delete room.member_names[handle];
    room.epoch += 1;
    return json(publicRoom(room));
  }

  if (slug[0] === "chats" && slug[2] === "messages" && method === "GET") {
    if (!roomForMember(slug[1], actor.handle)) return text("chat not found", 404);
    const items = db.messages.filter((m) => m.room_id === slug[1]);
    return json({ items, total: items.length });
  }

  if (slug[0] === "chats" && slug[2] === "messages" && method === "POST") {
    const room = roomForMember(slug[1], actor.handle);
    if (!room) return text("chat not found", 404);
    if (db.messages.length >= LIMITS.messages) return text("message limit reached", 429);
    const body = await readJson(request);
    if (body instanceof Response) return body;
    if (body.epoch !== room.epoch) return text("epoch mismatch; rotate MLS keys", 409);
    const msg: ChatMessage = {
      id: id(),
      room_id: room.id,
      epoch: room.epoch,
      nonce_hex: clip(body.nonce_hex, 64),
      ciphertext_hex: clip(body.ciphertext_hex, 16_384),
      franking_tag_hex: clip(body.franking_tag_hex, 128),
      sender_verifying_key_hex: clip(body.sender_verifying_key_hex, 128),
      sender_signature_hex: clip(body.sender_signature_hex, 128),
      created_unix: Math.floor(Date.now() / 1000),
    };
    db.messages.push(msg);
    for (const listener of db.listeners.get(room.id) ?? []) listener(JSON.stringify(msg));
    return json(msg, 201);
  }

  if (path === "moderation/reports" && method === "GET") {
    if (!actor.steward) return text("forbidden", 403);
    return json({ items: db.reports, total: db.reports.length });
  }

  if (path === "moderation/reports" && method === "POST") {
    if (db.reports.length >= LIMITS.reports) return text("report limit reached", 429);
    const body = await readJson(request);
    if (body instanceof Response) return body;
    const msg = db.messages.find((m) => m.id === body.message_id);
    if (!msg) return text("message not found", 404);
    if (!roomForMember(msg.room_id, actor.handle)) return text("forbidden", 403);
    const metadata = `${msg.room_id}|${msg.epoch}|${msg.nonce_hex}|${msg.ciphertext_hex}`;
    const key = Buffer.from(String(body.franking_key_hex ?? ""), "hex");
    const plaintext = clip(body.revealed_plaintext);
    const tag = createHmac("sha256", key).update(`${plaintext}|${metadata}`).digest("hex");
    if (tag !== msg.franking_tag_hex) return text("franking verification failed", 400);
    const report: Report = {
      id: id(),
      report_kind: "franked_message",
      category: clip(body.category, 40),
      statutory_basis: LEGAL.statutory_framework,
      target_kind: "chat_message",
      target_id: msg.id,
      room_id: msg.room_id,
      message_id: msg.id,
      revealed_plaintext: plaintext,
      verification_status: "verified",
      visibility: "author_only",
      decision: null,
    };
    db.reports.unshift(report);
    return json({ id: report.id, verification_status: report.verification_status }, 201);
  }

  if (slug[0] === "moderation" && slug[1] === "reports" && slug[3] === "decide" && method === "POST") {
    if (!actor.steward) return text("forbidden", 403);
    const body = await readJson(request);
    if (body instanceof Response) return body;
    const decision = clip(body.decision, 40);
    if (
      decision !== "dismiss" &&
      decision !== "restrict_public_visibility" &&
      decision !== "statutory_takedown" &&
      decision !== "suspend_room_statutory"
    ) {
      return text("invalid decision", 400);
    }
    const report = db.reports.find((r) => r.id === slug[2]);
    if (!report) return text("report not found", 404);
    report.decision = decision;
    const visibility =
      decision === "dismiss" ? "public" : decision === "restrict_public_visibility" ? "author_only" : "statutory_removed";
    report.visibility = visibility;
    if (report.target_kind === "marketplace") {
      const listing = db.listings.find((item) => item.id === report.target_id);
      if (listing) listing.visibility = visibility as Visibility;
    }
    if (report.target_kind === "group") {
      const group = db.groups.find((item) => item.id === report.target_id);
      if (group) group.visibility = visibility as Visibility;
    }
    if (report.target_kind === "group_post") {
      const post = db.posts.find((item) => item.id === report.target_id);
      if (post) post.visibility = visibility as Visibility;
    }
    if (decision === "suspend_room_statutory" && report.room_id) {
      const room = db.rooms.find((item) => item.id === report.room_id);
      if (room) room.room_status = "suspended_statutory";
    }
    return json({ id: report.id, decision: report.decision, visibility: report.visibility });
  }

  if (path === "moderation/transparency" && method === "GET") {
    return json({
      statutory_only: true,
      statutory_framework: LEGAL.statutory_framework,
      default_public_action: LEGAL.default_public_action,
      takedown_sla_hours: LEGAL.takedown_sla_hours,
      counts: {
        reports_received: db.reports.length,
        dismissed: db.reports.filter((r) => r.decision === "dismiss").length,
        restrict_public_visibility: db.reports.filter((r) => r.visibility === "author_only").length,
        statutory_takedown: db.reports.filter((r) => r.decision === "statutory_takedown").length,
        suspend_room_statutory: db.reports.filter((r) => r.decision === "suspend_room_statutory").length,
      },
    });
  }

  if (path === "ads/candidates" && method === "GET") {
    const items = [
      {
        id: "ad-mandurah-gardens",
        business_name: "Mandurah Native Gardens",
        headline: "Local natives for verge and courtyard plantings",
        topics: ["gardening", "community"],
        region: "WA-Perth",
        click_url: "https://social.au/local/mandurah-native-gardens",
      },
      {
        id: "ad-touring-tyres",
        business_name: "Peel Touring Tyres",
        headline: "All-terrain tyres fitted in Mandurah this week",
        topics: ["4wd", "touring"],
        region: "WA-Perth",
        click_url: "https://social.au/local/peel-touring-tyres",
      },
      {
        id: "ad-coastal-kayak",
        business_name: "Mandurah Estuary Kayaks",
        headline: "Sunrise estuary hire with local guides",
        topics: ["coastal", "photography"],
        region: "WA-Perth",
        click_url: "https://social.au/local/mandurah-estuary-kayaks",
      },
    ];
    return json({ items, total: items.length, tracking: "none" });
  }

  if (path === "media/capability" && method === "POST") {
    const body = await readJson(request);
    if (body instanceof Response) return body;
    const mediaId = clip(body.media_id, 80) || "demo";
    return json({ token: "preview", ttl_seconds: 60, url: `/api/v1/media/${mediaId}?cap=preview` });
  }

  if (slug[0] === "media" && slug[1] && method === "GET") {
    return json({ media_id: slug[1], present: false, capability_ok: true });
  }

  if (path === "legal-compliance" && method === "GET") {
    return json(LEGAL);
  }

  return text("not found", 404);
}
