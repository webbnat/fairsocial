"use client";

import { useEffect, useState } from "react";
import { apiGet } from "../lib/api";

type FeedItem = { attributed_to?: string; author?: string; content?: string; text?: string };

export default function FeedPage() {
  const [posts, setPosts] = useState<FeedItem[]>([
    { author: "alice@social.au", text: "Coastal morning in Mandurah. Photos cloaked on device." },
    { author: "perth-4wd@social.au", text: "Sunday run to Dwellingup. Marketplace listing for a roof rack is up." },
  ]);

  useEffect(() => {
    apiGet<{ ordered_items?: FeedItem[] }>("/api/v1/feed")
      .then((feed) => {
        if (feed.ordered_items?.length) setPosts(feed.ordered_items);
      })
      .catch(() => undefined);
  }, []);

  return (
    <div className="grid">
      <section>
        <h1>Home feed</h1>
        <p className="muted">ActivityPub notes and carousels. No dwell or scroll telemetry is collected.</p>
        {posts.map((p) => (
          <article className="card" key={`${p.attributed_to ?? p.author}-${p.content ?? p.text}`} style={{ marginBottom: 12 }}>
            <strong>{p.attributed_to ?? p.author}</strong>
            <p>{p.content ?? p.text}</p>
          </article>
        ))}
      </section>
      <aside className="card ad">
        <h2>Contextual slot</h2>
        <p className="muted">Board: WA-Perth / Gardening</p>
        <p>Mandurah landscaping — matched to this regional topic board only.</p>
        <p className="muted">Aggregate impression counter. No user ID, cookie, or profile.</p>
      </aside>
    </div>
  );
}
