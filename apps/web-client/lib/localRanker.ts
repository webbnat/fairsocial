export type FeedCandidate = {
  id: string;
  author: string;
  topics: string[];
  created_at: number;
  summary: string;
  media_url: string | null;
  region: string;
  visibility: "public";
};

export type AdCandidate = {
  id: string;
  business_name: string;
  headline: string;
  topics: string[];
  region: string;
  click_url: string;
};

export type LocalWeights = {
  topics: Record<string, number>;
  creators: Record<string, number>;
  updatedAt: number;
};

const STORAGE_KEY = "fairsocial.localRanker.v1";
const HALF_LIFE_MS = 7 * 24 * 60 * 60 * 1000;
const PAUSE_BOOST_MS = 1500;
const SKIP_MS = 800;

type MemoryStore = {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
};

const memory: Record<string, string> = {};
const memoryStore: MemoryStore = {
  getItem: (key) => memory[key] ?? null,
  setItem: (key, value) => {
    memory[key] = value;
  },
  removeItem: (key) => {
    delete memory[key];
  },
};

function storage(): MemoryStore {
  if (typeof localStorage !== "undefined") return localStorage;
  return memoryStore;
}

function emptyWeights(now = Date.now()): LocalWeights {
  return { topics: {}, creators: {}, updatedAt: now };
}

function clamp(value: number): number {
  return Math.max(-4, Math.min(8, value));
}

function decayFactor(updatedAt: number, now: number): number {
  const age = Math.max(0, now - updatedAt);
  return Math.pow(0.5, age / HALF_LIFE_MS);
}

export function applyDecay(weights: LocalWeights, now = Date.now()): LocalWeights {
  const factor = decayFactor(weights.updatedAt, now);
  const topics: Record<string, number> = {};
  const creators: Record<string, number> = {};
  for (const [key, value] of Object.entries(weights.topics)) topics[key] = value * factor;
  for (const [key, value] of Object.entries(weights.creators)) creators[key] = value * factor;
  return { topics, creators, updatedAt: now };
}

export function loadWeights(now = Date.now()): LocalWeights {
  const raw = storage().getItem(STORAGE_KEY);
  if (!raw) return emptyWeights(now);
  try {
    const parsed = JSON.parse(raw) as LocalWeights;
    return applyDecay(
      {
        topics: parsed.topics ?? {},
        creators: parsed.creators ?? {},
        updatedAt: parsed.updatedAt ?? now,
      },
      now,
    );
  } catch {
    return emptyWeights(now);
  }
}

export function saveWeights(weights: LocalWeights): void {
  storage().setItem(STORAGE_KEY, JSON.stringify(weights));
}

export function resetWeights(now = Date.now()): LocalWeights {
  storage().removeItem(STORAGE_KEY);
  const fresh = emptyWeights(now);
  saveWeights(fresh);
  return fresh;
}

function bump(map: Record<string, number>, key: string, delta: number) {
  map[key] = clamp((map[key] ?? 0) + delta);
}

function applySignal(post: FeedCandidate, topicDelta: number, creatorDelta: number, now = Date.now()): LocalWeights {
  const weights = loadWeights(now);
  for (const topic of post.topics) bump(weights.topics, topic.toLowerCase(), topicDelta);
  bump(weights.creators, post.author, creatorDelta);
  weights.updatedAt = now;
  saveWeights(weights);
  return weights;
}

export function recordPause(post: FeedCandidate, pauseMs: number, now = Date.now()): LocalWeights {
  if (pauseMs >= PAUSE_BOOST_MS) return applySignal(post, 0.35, 0.2, now);
  if (pauseMs > 0 && pauseMs < SKIP_MS) return recordSkip(post, now);
  return loadWeights(now);
}

export function recordSkip(post: FeedCandidate, now = Date.now()): LocalWeights {
  return applySignal(post, -0.15, -0.05, now);
}

export function moreLikeThis(post: FeedCandidate, now = Date.now()): LocalWeights {
  return applySignal(post, 1.1, 0.6, now);
}

export function showLess(post: FeedCandidate, now = Date.now()): LocalWeights {
  return applySignal(post, -1.2, -0.7, now);
}

export function scorePost(post: FeedCandidate, weights: LocalWeights, now = Date.now()): number {
  const ageHours = Math.max(0, (now / 1000 - post.created_at) / 3600);
  const recency = 1 / (1 + ageHours / 24);
  const topicScore = post.topics.reduce((sum, topic) => sum + (weights.topics[topic.toLowerCase()] ?? 0), 0);
  const creatorScore = weights.creators[post.author] ?? 0;
  return recency + topicScore + creatorScore * 0.6;
}

export function rankPosts(
  candidates: FeedCandidate[],
  mode: "chronological" | "ranked",
  weights = loadWeights(),
  now = Date.now(),
): FeedCandidate[] {
  const copy = candidates.filter((item) => item.visibility === "public").slice();
  if (mode === "chronological") {
    copy.sort((a, b) => b.created_at - a.created_at || a.id.localeCompare(b.id));
    return copy;
  }
  copy.sort((a, b) => {
    const delta = scorePost(b, weights, now) - scorePost(a, weights, now);
    return delta !== 0 ? delta : b.created_at - a.created_at;
  });
  return copy;
}

export function pickAd(ads: AdCandidate[], weights = loadWeights()): AdCandidate | null {
  if (ads.length === 0) return null;
  let best = ads[0];
  let bestScore = Number.NEGATIVE_INFINITY;
  for (const ad of ads) {
    const score = ad.topics.reduce((sum, topic) => sum + (weights.topics[topic.toLowerCase()] ?? 0), 0);
    if (score > bestScore || (score === bestScore && ad.id.localeCompare(best.id) < 0)) {
      best = ad;
      bestScore = score;
    }
  }
  return best;
}

export function rankingBytesUploaded(): 0 {
  return 0;
}
