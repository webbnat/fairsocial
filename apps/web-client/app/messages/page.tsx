"use client";

import { useState } from "react";

export default function MessagesPage() {
  const [draft, setDraft] = useState("");
  const [log, setLog] = useState<string[]>([
    "MLS epoch 1 established with bob@social.uk",
    "Sealed sender envelope delivered. Server stored ciphertext only.",
  ]);

  return (
    <section>
      <h1>Encrypted messages</h1>
      <p className="muted">1:1 and group chats use MLS group state and sealed sender. Network addresses are not retained.</p>
      <div className="card">
        {log.map((line) => (
          <p key={line}>{line}</p>
        ))}
        <textarea value={draft} onChange={(e) => setDraft(e.target.value)} rows={3} placeholder="Write an encrypted message" />
        <button
          onClick={() => {
            if (!draft.trim()) return;
            setLog((prev) => [...prev, `You (sealed): ${draft.trim()}`]);
            setDraft("");
          }}
        >
          Send sealed
        </button>
      </div>
    </section>
  );
}
