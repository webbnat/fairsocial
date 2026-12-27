import { handlePreviewApi, roomForMember, subscribeRoom } from "../../../../lib/preview-store";
import { requireActor } from "../../../../lib/session";

export const dynamic = "force-dynamic";

const ALLOWED_PREFIXES = ["me", "feed", "ads", "media", "marketplace", "groups", "chats", "moderation", "legal-compliance"];

function allowedPath(slug: string[]) {
  return slug.length > 0 && ALLOWED_PREFIXES.includes(slug[0]) && slug.every((part) => part.length > 0 && part.length < 120);
}

function sameOriginWrite(request: Request) {
  if (request.method === "GET" || request.method === "HEAD") return true;
  const site = request.headers.get("sec-fetch-site");
  if (site === "same-origin" || site === "none") return true;
  if (site) return false;
  const origin = request.headers.get("origin");
  return origin === null;
}

async function proxyUpstream(request: Request, slug: string[], origin: string) {
  let targetOrigin: URL;
  try {
    targetOrigin = new URL(origin);
  } catch {
    return new Response("upstream unavailable", { status: 502 });
  }
  if (targetOrigin.protocol !== "http:" && targetOrigin.protocol !== "https:") {
    return new Response("upstream unavailable", { status: 502 });
  }
  const url = new URL(request.url);
  const target = `${targetOrigin.origin}/api/v1/${slug.map(encodeURIComponent).join("/")}${url.search}`;
  const headers = new Headers();
  const contentType = request.headers.get("content-type");
  if (contentType) headers.set("content-type", contentType);
  headers.set("accept", "application/json");
  const init: RequestInit = { method: request.method, headers };
  if (request.method !== "GET" && request.method !== "HEAD") {
    const body = await request.arrayBuffer();
    if (body.byteLength > 32_768) return new Response("payload too large", { status: 413 });
    init.body = body;
  }
  return fetch(target, init);
}

async function proxyOrPreview(request: Request, slug: string[]) {
  if (!allowedPath(slug)) return new Response("not found", { status: 404 });
  if (!sameOriginWrite(request)) return new Response("forbidden", { status: 403 });

  const actor = await requireActor(request);
  if (actor instanceof Response) return actor;

  const origin = process.env.FAIRSOCIAL_API_ORIGIN?.trim();
  if (origin) return proxyUpstream(request, slug, origin);

  if (slug[0] === "chats" && slug[2] === "stream" && request.method === "GET") {
    const room = roomForMember(slug[1], actor.handle);
    if (!room) return new Response("chat not found", { status: 404 });
    const stream = new ReadableStream({
      start(controller) {
        const encoder = new TextEncoder();
        const unsubscribe = subscribeRoom(room.id, (payload) => {
          controller.enqueue(encoder.encode(`event: message\ndata: ${payload}\n\n`));
        });
        if (!unsubscribe) {
          controller.close();
          return;
        }
        const keepAlive = setInterval(() => {
          controller.enqueue(encoder.encode(`: keepalive\n\n`));
        }, 15000);
        request.signal.addEventListener("abort", () => {
          clearInterval(keepAlive);
          unsubscribe();
          controller.close();
        });
      },
    });
    return new Response(stream, {
      headers: {
        "content-type": "text/event-stream",
        "cache-control": "private, no-store",
        connection: "keep-alive",
      },
    });
  }
  return handlePreviewApi(request, slug, actor);
}

export async function GET(request: Request, context: { params: Promise<{ slug: string[] }> }) {
  const { slug } = await context.params;
  return proxyOrPreview(request, slug);
}

export async function POST(request: Request, context: { params: Promise<{ slug: string[] }> }) {
  const { slug } = await context.params;
  return proxyOrPreview(request, slug);
}

export async function PATCH(request: Request, context: { params: Promise<{ slug: string[] }> }) {
  const { slug } = await context.params;
  return proxyOrPreview(request, slug);
}

export async function DELETE(request: Request, context: { params: Promise<{ slug: string[] }> }) {
  const { slug } = await context.params;
  return proxyOrPreview(request, slug);
}
