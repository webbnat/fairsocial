import { handlePreviewApi, subscribeRoom } from "../../../../lib/preview-store";

export const dynamic = "force-dynamic";

async function proxyOrPreview(request: Request, slug: string[]) {
  const origin = process.env.FAIRSOCIAL_API_ORIGIN?.trim();
  const url = new URL(request.url);
  if (origin) {
    const target = `${origin}/api/v1/${slug.join("/")}${url.search}`;
    const headers = new Headers(request.headers);
    headers.delete("host");
    const init: RequestInit = { method: request.method, headers };
    if (request.method !== "GET" && request.method !== "HEAD") {
      init.body = await request.arrayBuffer();
    }
    return fetch(target, init);
  }
  if (slug[0] === "chats" && slug[2] === "stream" && request.method === "GET") {
    const roomId = slug[1];
    const stream = new ReadableStream({
      start(controller) {
        const encoder = new TextEncoder();
        const unsubscribe = subscribeRoom(roomId, (payload) => {
          controller.enqueue(encoder.encode(`event: message\ndata: ${payload}\n\n`));
        });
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
        "cache-control": "no-cache, no-transform",
        connection: "keep-alive",
      },
    });
  }
  return handlePreviewApi(request, slug);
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
