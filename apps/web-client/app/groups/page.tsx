"use client";

import { FormEvent, useEffect, useState } from "react";
import { apiGet, apiSend, DEMO_HANDLE } from "../../lib/api";

type Group = {
  id: string;
  name: string;
  description: string;
  region: string;
  topic: string;
  founder_handle: string;
  member_count: number;
  joined?: boolean;
};

type Post = { id: string; author_handle: string; body: string };

export default function GroupsPage() {
  const [groups, setGroups] = useState<Group[]>([]);
  const [joined, setJoined] = useState<Record<string, boolean>>({});
  const [posts, setPosts] = useState<Record<string, Post[]>>({});
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const [form, setForm] = useState({
    name: "",
    description: "",
    region: "WA-Perth",
    topic: "Community",
  });

  async function refresh() {
    const data = await apiGet<{ items: Group[] }>(`/api/v1/groups?viewer=${encodeURIComponent(DEMO_HANDLE)}`);
    setGroups(data.items);
    setJoined(Object.fromEntries(data.items.map((group) => [group.id, Boolean(group.joined)])));
    const nextPosts: Record<string, Post[]> = {};
    for (const group of data.items) {
      const listed = await apiGet<{ items: Post[] }>(
        `/api/v1/groups/${group.id}/posts?viewer=${encodeURIComponent(DEMO_HANDLE)}`,
      );
      nextPosts[group.id] = listed.items;
    }
    setPosts(nextPosts);
  }

  useEffect(() => {
    refresh().catch((err) => setError(err instanceof Error ? err.message : "load failed"));
  }, []);

  async function onCreate(e: FormEvent) {
    e.preventDefault();
    setError(null);
    try {
      await apiSend("/api/v1/groups", "POST", { ...form, founder_handle: DEMO_HANDLE });
      setForm({ ...form, name: "", description: "" });
      await refresh();
    } catch (err) {
      setError(err instanceof Error ? err.message : "create failed");
    }
  }

  return (
    <section>
      <h1>Groups</h1>
      <p className="muted">Public group discovery shows public groups only. Rosters stay local to membership actions.</p>
      <form className="card" onSubmit={onCreate}>
        <h2>Create group</h2>
        <input value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="Group name" required />
        <textarea
          value={form.description}
          onChange={(e) => setForm({ ...form, description: e.target.value })}
          placeholder="Description"
          required
        />
        <div className="row">
          <input value={form.region} onChange={(e) => setForm({ ...form, region: e.target.value })} placeholder="Region" />
          <input value={form.topic} onChange={(e) => setForm({ ...form, topic: e.target.value })} placeholder="Topic" />
        </div>
        <button type="submit">Create group</button>
      </form>
      {error && <p>{error}</p>}
      {groups.map((group) => (
        <article className="card" key={group.id} style={{ marginTop: 12 }}>
          <h2>{group.name}</h2>
          <p>{group.description}</p>
          <p className="muted">
            {group.region} · {group.topic} · {group.member_count} members
          </p>
          <button
            type="button"
            onClick={async () => {
              const path = joined[group.id] ? "leave" : "join";
              await apiSend(`/api/v1/groups/${group.id}/${path}`, "POST", { member_handle: DEMO_HANDLE });
              setJoined((prev) => ({ ...prev, [group.id]: !prev[group.id] }));
              await refresh();
            }}
          >
            {joined[group.id] ? "Leave" : "Join"}
          </button>
          <div style={{ marginTop: 12 }}>
            {(posts[group.id] ?? []).map((post) => (
              <p key={post.id}>
                <strong>{post.author_handle}</strong>: {post.body}
              </p>
            ))}
            <textarea
              value={drafts[group.id] ?? ""}
              onChange={(e) => setDrafts((prev) => ({ ...prev, [group.id]: e.target.value }))}
              placeholder="Write a group post"
            />
            <button
              type="button"
              onClick={async () => {
                const body = (drafts[group.id] ?? "").trim();
                if (!body) return;
                await apiSend(`/api/v1/groups/${group.id}/posts`, "POST", {
                  author_handle: DEMO_HANDLE,
                  body,
                });
                setDrafts((prev) => ({ ...prev, [group.id]: "" }));
                await refresh();
              }}
            >
              Post
            </button>
          </div>
        </article>
      ))}
    </section>
  );
}
