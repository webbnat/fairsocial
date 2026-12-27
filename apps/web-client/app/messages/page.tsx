"use client";

import { FormEvent, useEffect, useMemo, useState } from "react";
import { apiGet, apiSend, DEMO_HANDLE } from "../../lib/api";
import { createRoomKey, decryptChatMessage, encryptChatMessage } from "../../lib/chat-crypto";

type Room = {
  id: string;
  name: string;
  epoch: number;
  members: string[];
  room_status: string;
};

type CipherMessage = {
  id: string;
  epoch: number;
  nonce_hex: string;
  ciphertext_hex: string;
  franking_tag_hex: string;
};

type OpenMessage = CipherMessage & { body: string; frankingKeyHex: string | null };

function demoMember(handle: string) {
  return {
    handle,
    verifying_key_hex: "11".repeat(32),
    kem_public_hex: "22".repeat(32),
  };
}

export default function MessagesPage() {
  const [rooms, setRooms] = useState<Room[]>([]);
  const [active, setActive] = useState<string | null>(null);
  const [messages, setMessages] = useState<OpenMessage[]>([]);
  const [draft, setDraft] = useState("");
  const [roomName, setRoomName] = useState("Trail crew");
  const [memberHandle, setMemberHandle] = useState("bob@social.au");
  const [error, setError] = useState<string | null>(null);
  const activeRoom = useMemo(() => rooms.find((r) => r.id === active) ?? null, [rooms, active]);

  async function refreshRooms() {
    const data = await apiGet<{ items: Room[] }>("/api/v1/chats");
    setRooms(data.items);
    if (!active && data.items[0]) setActive(data.items[0].id);
  }

  async function refreshMessages(room: Room) {
    const data = await apiGet<{ items: CipherMessage[] }>(`/api/v1/chats/${room.id}/messages`);
    const opened: OpenMessage[] = [];
    for (const msg of data.items) {
      const clear = await decryptChatMessage(room.id, msg.epoch, msg.nonce_hex, msg.ciphertext_hex);
      opened.push({
        ...msg,
        body: clear?.body ?? "[encrypted message]",
        frankingKeyHex: clear?.frankingKeyHex ?? null,
      });
    }
    setMessages(opened);
  }

  useEffect(() => {
    refreshRooms().catch((err) => setError(err instanceof Error ? err.message : "load failed"));
  }, []);

  useEffect(() => {
    if (!activeRoom) return;
    refreshMessages(activeRoom).catch((err) => setError(err instanceof Error ? err.message : "load failed"));
    const source = new EventSource(`/api/v1/chats/${activeRoom.id}/stream`);
    source.addEventListener("message", () => {
      refreshMessages(activeRoom).catch(() => undefined);
    });
    return () => source.close();
  }, [activeRoom?.id, activeRoom?.epoch]);

  async function onCreate(e: FormEvent) {
    e.preventDefault();
    const room = await apiSend<Room>("/api/v1/chats", "POST", {
      name: roomName,
      founder: demoMember(DEMO_HANDLE),
    });
    await createRoomKey(room.id, room.epoch);
    setActive(room.id);
    await refreshRooms();
  }

  return (
    <section>
      <h1>Encrypted group chats</h1>
      <p className="muted">
        Messages are encrypted in the browser. The node stores ciphertext and franking tags only. Network addresses are
        not retained.
      </p>
      <form className="card" onSubmit={onCreate}>
        <h2>Create group chat</h2>
        <input value={roomName} onChange={(e) => setRoomName(e.target.value)} />
        <button type="submit">Create chat</button>
      </form>
      {error && <p>{error}</p>}
      <div className="row" style={{ marginTop: 16 }}>
        {rooms.map((room) => (
          <button key={room.id} type="button" onClick={() => setActive(room.id)}>
            {room.name} · epoch {room.epoch}
          </button>
        ))}
      </div>
      {activeRoom && (
        <div className="card" style={{ marginTop: 16 }}>
          <h2>{activeRoom.name}</h2>
          <p className="muted">Members: {activeRoom.members.join(", ")}</p>
          <div className="row">
            <input value={memberHandle} onChange={(e) => setMemberHandle(e.target.value)} />
            <button
              type="button"
              onClick={async () => {
                const room = await apiSend<Room>(`/api/v1/chats/${activeRoom.id}/members`, "POST", {
                  member: demoMember(memberHandle),
                });
                await createRoomKey(room.id, room.epoch);
                await refreshRooms();
              }}
            >
              Add member
            </button>
            <button
              type="button"
              onClick={async () => {
                const room = await apiSend<Room>(
                  `/api/v1/chats/${activeRoom.id}/members/${encodeURIComponent(memberHandle)}`,
                  "DELETE",
                );
                await createRoomKey(room.id, room.epoch);
                await refreshRooms();
              }}
            >
              Kick member
            </button>
          </div>
          {messages.map((msg) => (
            <article key={msg.id} style={{ marginTop: 12 }}>
              <p>{msg.body}</p>
              {msg.frankingKeyHex && (
                <button
                  type="button"
                  onClick={async () => {
                    await apiSend("/api/v1/moderation/reports", "POST", {
                      reporter_handle: DEMO_HANDLE,
                      room_id: activeRoom.id,
                      message_id: msg.id,
                      category: "violent_threats",
                      revealed_plaintext: msg.body,
                      franking_key_hex: msg.frankingKeyHex,
                    });
                  }}
                >
                  Report illegal content
                </button>
              )}
            </article>
          ))}
          <textarea value={draft} onChange={(e) => setDraft(e.target.value)} rows={3} placeholder="Write an encrypted message" />
          <button
            type="button"
            onClick={async () => {
              if (!draft.trim()) return;
              const sealed = await encryptChatMessage(activeRoom.id, activeRoom.epoch, draft.trim());
              await apiSend(`/api/v1/chats/${activeRoom.id}/messages`, "POST", {
                sender_handle: DEMO_HANDLE,
                epoch: activeRoom.epoch,
                ...sealed,
              });
              setDraft("");
              await refreshMessages(activeRoom);
            }}
          >
            Send encrypted
          </button>
        </div>
      )}
    </section>
  );
}
