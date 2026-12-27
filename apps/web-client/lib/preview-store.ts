import { createHmac, randomBytes } from "node:crypto";

type Visibility = "public" | "author_only" | "statutory_removed";

type Listing = {
  id: string;
  title: string;
  body: string;
  category: string;
  region: string;
  price_label: string;
  seller_handle: string;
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

function visibleTo(visibility: Visibility, owner: string, viewer?: string | null) {
  if (visibility === "statutory_removed") return false;
  if (visibility === "public") return true;
  return Boolean(viewer && viewer === owner);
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
  };
}

const globalStore = globalThis as unknown as { fairsocialPreview?: Store };

function store(): Store {
  globalStore.fairsocialPreview ??= seed();
  return globalStore.fairsocialPreview;
}

function json(data: unknown, status = 200) {
  return Response.json(data, { status });
}

function text(message: string, status: number) {
  return new Response(message, { status });
}

function publicListing(item: Listing) {
  const { visibility: _visibility, ...rest } = item;
  return rest;
}

function publicGroup(item: Group, viewer?: string | null) {
  return {
    id: item.id,
    name: item.name,
    description: item.description,
    region: item.region,
    topic: item.topic,
    founder_handle: item.founder_handle,
    member_count: item.members.length,
    joined: Boolean(viewer && item.members.includes(viewer)),
  };
}

function queueFlag(kind: string, targetId: string, category: string, visibility: string) {
  store().reports.unshift({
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

export function subscribeRoom(roomId: string, listener: (payload: string) => void) {
  const set = store().listeners.get(roomId) ?? new Set();
  set.add(listener);
  store().listeners.set(roomId, set);
  return () => set.delete(listener);
}

export async function handlePreviewApi(request: Request, slug: string[]): Promise<Response> {
  const url = new URL(request.url);
  const method = request.method.toUpperCase();
  const path = slug.join("/");
  const viewer = url.searchParams.get("viewer");
  const db = store();

  if (path === "feed" && method === "GET") {
    return json({
      total_items: 2,
      ordered_items: [
        { attributed_to: "alice@social.au", content: "Coastal morning in Mandurah. Photos cloaked on device." },
        { attributed_to: "perth-4wd@social.au", content: "Sunday run to Dwellingup. Marketplace listing for a roof rack is up." },
      ],
    });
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
    const body = await request.json();
    const screened = screen(`${body.title} ${body.body}`);
    if (screened.action === "takedown") {
      queueFlag("marketplace", "rejected", screened.category ?? "terrorism_extremism", "statutory_removed");
      return text("statutory_takedown", 451);
    }
    const listing: Listing = {
      id: id(),
      title: body.title,
      body: body.body,
      category: body.category,
      region: body.region,
      price_label: body.price_label,
      seller_handle: body.seller_handle,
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
    const body = await request.json();
    const listing = db.listings.find((item) => item.id === slug[1]);
    if (!listing) return text("listing not found", 404);
    listing.listing_status = body.listing_status;
    return json({ id: listing.id, listing_status: listing.listing_status });
  }

  if (slug[0] === "marketplace" && slug[1] && method === "DELETE") {
    const listing = db.listings.find((item) => item.id === slug[1]);
    if (!listing) return text("listing not found", 404);
    listing.listing_status = "deleted";
    return new Response(null, { status: 204 });
  }

  if (path === "groups" && method === "GET") {
    const items = db.groups
      .filter((g) => visibleTo(g.visibility, g.founder_handle, viewer))
      .map((g) => publicGroup(g, viewer));
    return json({ items, total: items.length });
  }

  if (path === "groups" && method === "POST") {
    const body = await request.json();
    const screened = screen(`${body.name} ${body.description}`);
    if (screened.action === "takedown") {
      queueFlag("group", "rejected", screened.category ?? "terrorism_extremism", "statutory_removed");
      return text("statutory_takedown", 451);
    }
    const group: Group = {
      id: id(),
      name: body.name,
      description: body.description,
      region: body.region,
      topic: body.topic,
      founder_handle: body.founder_handle,
      members: [body.founder_handle],
      visibility: screened.visibility,
    };
    db.groups.unshift(group);
    if (screened.action === "restrict") {
      queueFlag("group", group.id, screened.category ?? "hate_speech_incitement", "author_only");
    }
    return json(publicGroup(group, body.founder_handle), 201);
  }

  if (slug[0] === "groups" && slug[2] === "join" && method === "POST") {
    const body = await request.json();
    const group = db.groups.find((g) => g.id === slug[1]);
    if (!group) return text("group not found", 404);
    if (!group.members.includes(body.member_handle)) group.members.push(body.member_handle);
    return json({ joined: true, group_id: group.id });
  }

  if (slug[0] === "groups" && slug[2] === "leave" && method === "POST") {
    const body = await request.json();
    const group = db.groups.find((g) => g.id === slug[1]);
    if (!group) return text("group not found", 404);
    group.members = group.members.filter((m) => m !== body.member_handle);
    return json({ left: true, group_id: group.id });
  }

  if (slug[0] === "groups" && slug[2] === "posts" && method === "GET") {
    const items = db.posts
      .filter((p) => p.group_id === slug[1] && visibleTo(p.visibility, p.author_handle, viewer))
      .map(({ visibility: _v, ...rest }) => rest);
    return json({ items, total: items.length });
  }

  if (slug[0] === "groups" && slug[2] === "posts" && method === "POST") {
    const body = await request.json();
    const screened = screen(body.body);
    if (screened.action === "takedown") {
      queueFlag("group_post", "rejected", screened.category ?? "terrorism_extremism", "statutory_removed");
      return text("statutory_takedown", 451);
    }
    const post: Post = {
      id: id(),
      group_id: slug[1],
      author_handle: body.author_handle,
      body: body.body,
      visibility: screened.visibility,
    };
    db.posts.push(post);
    if (screened.action === "restrict") {
      queueFlag("group_post", post.id, screened.category ?? "hate_speech_incitement", "author_only");
    }
    const { visibility: _v, ...rest } = post;
    return json(rest, 201);
  }

  if (path === "chats" && method === "GET") {
    const items = db.rooms.filter((r) => r.room_status !== "suspended_statutory");
    return json({ items, total: items.length });
  }

  if (path === "chats" && method === "POST") {
    const body = await request.json();
    const room: Room = {
      id: id(),
      name: body.name,
      founder_handle: body.founder.handle,
      epoch: 0,
      member_cap: LEGAL.max_private_e2ee_group_size,
      room_status: "active",
      members: [body.founder.handle],
    };
    db.rooms.unshift(room);
    return json(room, 201);
  }

  if (slug[0] === "chats" && slug[2] === "members" && slug.length === 3 && method === "POST") {
    const body = await request.json();
    const room = db.rooms.find((r) => r.id === slug[1]);
    if (!room) return text("chat not found", 404);
    if (room.members.length >= room.member_cap) return text("private E2EE group size cap reached", 400);
    if (!room.members.includes(body.member.handle)) room.members.push(body.member.handle);
    room.epoch += 1;
    return json(room);
  }

  if (slug[0] === "chats" && slug[2] === "members" && slug[3] && method === "DELETE") {
    const room = db.rooms.find((r) => r.id === slug[1]);
    if (!room) return text("chat not found", 404);
    const handle = decodeURIComponent(slug[3]);
    room.members = room.members.filter((m) => m !== handle);
    room.epoch += 1;
    return json(room);
  }

  if (slug[0] === "chats" && slug[2] === "messages" && method === "GET") {
    const items = db.messages.filter((m) => m.room_id === slug[1]);
    return json({ items, total: items.length });
  }

  if (slug[0] === "chats" && slug[2] === "messages" && method === "POST") {
    const body = await request.json();
    const room = db.rooms.find((r) => r.id === slug[1]);
    if (!room) return text("chat not found", 404);
    if (body.epoch !== room.epoch) return text("epoch mismatch; rotate MLS keys", 409);
    const msg: ChatMessage = {
      id: id(),
      room_id: room.id,
      epoch: body.epoch,
      nonce_hex: body.nonce_hex,
      ciphertext_hex: body.ciphertext_hex,
      franking_tag_hex: body.franking_tag_hex,
      sender_verifying_key_hex: body.sender_verifying_key_hex,
      sender_signature_hex: body.sender_signature_hex,
      created_unix: Math.floor(Date.now() / 1000),
    };
    db.messages.push(msg);
    for (const listener of db.listeners.get(room.id) ?? []) listener(JSON.stringify(msg));
    return json(msg, 201);
  }

  if (path === "moderation/reports" && method === "GET") {
    return json({ items: db.reports, total: db.reports.length });
  }

  if (path === "moderation/reports" && method === "POST") {
    const body = await request.json();
    const msg = db.messages.find((m) => m.id === body.message_id);
    if (!msg) return text("message not found", 404);
    const metadata = `${msg.room_id}|${msg.epoch}|${msg.nonce_hex}|${msg.ciphertext_hex}`;
    const key = Buffer.from(body.franking_key_hex, "hex");
    const tag = createHmac("sha256", key).update(`${body.revealed_plaintext}|${metadata}`).digest("hex");
    if (tag !== msg.franking_tag_hex) return text("franking verification failed", 400);
    const report: Report = {
      id: id(),
      report_kind: "franked_message",
      category: body.category,
      statutory_basis: LEGAL.statutory_framework,
      target_kind: "chat_message",
      target_id: body.message_id,
      room_id: body.room_id,
      message_id: body.message_id,
      revealed_plaintext: body.revealed_plaintext,
      verification_status: "verified",
      visibility: "author_only",
      decision: null,
    };
    db.reports.unshift(report);
    return json(report, 201);
  }

  if (slug[0] === "moderation" && slug[1] === "reports" && slug[3] === "decide" && method === "POST") {
    const body = await request.json();
    const report = db.reports.find((r) => r.id === slug[2]);
    if (!report) return text("report not found", 404);
    report.decision = body.decision;
    const visibility =
      body.decision === "dismiss"
        ? "public"
        : body.decision === "restrict_public_visibility"
          ? "author_only"
          : "statutory_removed";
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
    if (body.decision === "suspend_room_statutory" && report.room_id) {
      const room = db.rooms.find((item) => item.id === report.room_id);
      if (room) room.room_status = "suspended_statutory";
    }
    return json(report);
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

  if (path === "legal-compliance" && method === "GET") {
    return json(LEGAL);
  }

  return text("not found", 404);
}
