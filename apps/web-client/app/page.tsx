"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import { apiGet, apiSend } from "../lib/api";
import {
  loadWeights,
  moreLikeThis,
  pickAd,
  rankPosts,
  rankingBytesUploaded,
  recordPause,
  resetWeights,
  showLess,
  type AdCandidate,
  type FeedCandidate,
  type LocalWeights,
} from "../lib/localRanker";

type Mode = "chronological" | "ranked";

function FeedCard({
  post,
  onWeights,
}: {
  post: FeedCandidate;
  onWeights: (weights: LocalWeights) => void;
}) {
  const ref = useRef<HTMLElement | null>(null);
  const seenAt = useRef<number | null>(null);
  const [mediaReady, setMediaReady] = useState(false);

  useEffect(() => {
    const node = ref.current;
    if (!node) return;
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            seenAt.current = Date.now();
            if (post.media_url && !mediaReady) {
              const mediaId = post.media_url.split("/").pop()?.split("?")[0] ?? post.id;
              apiSend<{ url: string }>("/api/v1/media/capability", "POST", { media_id: mediaId })
                .then((cap) => apiGet(cap.url))
                .then(() => setMediaReady(true))
                .catch(() => setMediaReady(true));
            }
          } else if (seenAt.current) {
            onWeights(recordPause(post, Date.now() - seenAt.current));
            seenAt.current = null;
          }
        }
      },
      { threshold: 0.6 },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [post, mediaReady, onWeights]);

  return (
    <article className="card" ref={ref} style={{ marginBottom: 12 }}>
      <strong>{post.author}</strong>
      <p className="muted">
        {post.region} · {post.topics.join(", ")}
      </p>
      <p>{post.summary}</p>
      {post.media_url && (
        <div className="media-slot">
          {mediaReady ? "Media loaded for this card only" : "Media waits until this card is in view"}
        </div>
      )}
      <div className="row">
        <button type="button" onClick={() => onWeights(moreLikeThis(post))}>
          More like this
        </button>
        <button type="button" onClick={() => onWeights(showLess(post))}>
          Show less
        </button>
      </div>
    </article>
  );
}

export default function FeedPage() {
  const [candidates, setCandidates] = useState<FeedCandidate[]>([]);
  const [ads, setAds] = useState<AdCandidate[]>([]);
  const [mode, setMode] = useState<Mode>("ranked");
  const [weights, setWeights] = useState<LocalWeights>({ topics: {}, creators: {}, updatedAt: Date.now() });
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setWeights(loadWeights());
    Promise.all([
      apiGet<{ items: FeedCandidate[] }>("/api/v1/feed/candidates"),
      apiGet<{ items: AdCandidate[] }>("/api/v1/ads/candidates"),
    ])
      .then(([feed, adBatch]) => {
        setCandidates(feed.items.filter((item) => item.visibility === "public"));
        setAds(adBatch.items);
      })
      .catch((err) => setError(err instanceof Error ? err.message : "feed load failed"));
  }, []);

  const ordered = useMemo(() => rankPosts(candidates, mode, weights), [candidates, mode, weights]);
  const localAd = useMemo(() => pickAd(ads, weights), [ads, weights]);

  return (
    <div className="grid">
      <section>
        <h1>Home feed</h1>
        <p className="muted">
          The node sends a compact text candidate batch. Ranking stays on this device and is never uploaded.
        </p>
        <div className="row" style={{ marginBottom: 12 }}>
          <button type="button" onClick={() => setMode("chronological")} disabled={mode === "chronological"}>
            Chronological
          </button>
          <button type="button" onClick={() => setMode("ranked")} disabled={mode === "ranked"}>
            On-Device Ranked
          </button>
          <button type="button" onClick={() => setDrawerOpen((open) => !open)}>
            Your Local Algorithm
          </button>
        </div>
        {drawerOpen && (
          <aside className="card" style={{ marginBottom: 12 }}>
            <h2>Your Local Algorithm</h2>
            <p className="badge">0 bytes uploaded</p>
            <p className="muted">Topic weights stored only in this browser.</p>
            {Object.keys(weights.topics).length === 0 ? (
              <p className="muted">No local topic weights yet. Pause on a card or tap More like this.</p>
            ) : (
              <ul>
                {Object.entries(weights.topics)
                  .sort((a, b) => b[1] - a[1])
                  .map(([topic, value]) => (
                    <li key={topic}>
                      {topic}: {value.toFixed(2)}
                    </li>
                  ))}
              </ul>
            )}
            <button
              type="button"
              onClick={() => {
                setWeights(resetWeights());
              }}
            >
              Reset local weights
            </button>
            <p className="muted">Uploaded ranking bytes: {rankingBytesUploaded()}</p>
          </aside>
        )}
        {error && <p>{error}</p>}
        {ordered.map((post) => (
          <FeedCard key={post.id} post={post} onWeights={setWeights} />
        ))}
      </section>
      <aside className="card ad">
        <h2>Local ad</h2>
        {localAd ? (
          <>
            <p className="muted">
              {localAd.region} · {localAd.topics.join(", ")}
            </p>
            <strong>{localAd.business_name}</strong>
            <p>{localAd.headline}</p>
            <a href={localAd.click_url}>{localAd.click_url}</a>
            <p className="muted">Chosen on this device from the local ad candidate list. No profile was sent.</p>
          </>
        ) : (
          <p className="muted">No local ads in this batch.</p>
        )}
      </aside>
    </div>
  );
}
