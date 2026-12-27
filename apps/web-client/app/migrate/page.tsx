"use client";

import JSZip from "jszip";
import { useState } from "react";

function stripTrackers(text: string): { clean: string; count: number } {
  const patterns = [
    /("?(fbid|tracking_id|media_id|fbclid|utm_[a-z]+)"?\s*[:=]\s*"?[^",&}\s]+"?)/gi,
    /([?&](fbclid|utm_source|utm_medium|utm_campaign|tracking_id)=[^&\s]+)/gi,
  ];
  let clean = text;
  let count = 0;
  for (const re of patterns) {
    const matches = clean.match(re);
    count += matches?.length ?? 0;
    clean = clean.replace(re, "");
  }
  return { clean, count };
}

export default function MigratePage() {
  const [status, setStatus] = useState("Drop a Facebook, Instagram, or WhatsApp export ZIP. Parsing stays in this browser.");
  const [posts, setPosts] = useState<string[]>([]);

  return (
    <section>
      <h1>Archive migrator</h1>
      <p className="muted">{status}</p>
      <input
        type="file"
        accept=".zip"
        onChange={async (e) => {
          const file = e.target.files?.[0];
          if (!file) return;
          const zip = await JSZip.loadAsync(file);
          const found: string[] = [];
          let stripped = 0;
          let photos = 0;
          for (const [name, entry] of Object.entries(zip.files)) {
            if (entry.dir) continue;
            if (/\.(png|jpe?g|webp)$/i.test(name)) {
              photos += 1;
              continue;
            }
            const text = await entry.async("string");
            const { clean, count } = stripTrackers(text);
            stripped += count;
            const postMatch = clean.match(/"post"\s*:\s*"([^"]+)"/);
            if (postMatch) found.push(postMatch[1]);
            if (/whatsapp|chat with/i.test(name)) found.push(clean.slice(0, 180));
          }
          setPosts(found.slice(0, 8));
          setStatus(`Parsed locally. Trackers stripped: ${stripped}. Photos queued for cloak: ${photos}. Raw contacts were not uploaded.`);
        }}
      />
      {posts.map((p) => (
        <article className="card" key={p} style={{ marginTop: 12 }}>
          {p}
        </article>
      ))}
    </section>
  );
}
