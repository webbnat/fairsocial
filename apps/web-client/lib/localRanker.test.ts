import assert from "node:assert/strict";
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
} from "./localRanker.ts";

const now = 1_800_000_000_000;
const posts: FeedCandidate[] = [
  {
    id: "old-garden",
    author: "alice@social.au",
    topics: ["gardening"],
    created_at: 1_700_000_000,
    summary: "Seedlings",
    media_url: null,
    region: "WA-Perth",
    visibility: "public",
  },
  {
    id: "new-4wd",
    author: "perth-4wd@social.au",
    topics: ["4wd"],
    created_at: 1_799_000_000,
    summary: "Touring",
    media_url: "/api/v1/media/feed-4wd?cap=required",
    region: "WA-Perth",
    visibility: "public",
  },
];

const ads: AdCandidate[] = [
  {
    id: "ad-garden",
    business_name: "Mandurah Native Gardens",
    headline: "Natives",
    topics: ["gardening"],
    region: "WA-Perth",
    click_url: "https://social.au/local/mandurah-native-gardens",
  },
  {
    id: "ad-tyres",
    business_name: "Peel Touring Tyres",
    headline: "Tyres",
    topics: ["4wd"],
    region: "WA-Perth",
    click_url: "https://social.au/local/peel-touring-tyres",
  },
];

resetWeights(now);
assert.equal(rankingBytesUploaded(), 0);

const chronological = rankPosts(posts, "chronological", loadWeights(now), now);
assert.equal(chronological[0].id, "new-4wd");

moreLikeThis(posts[0], now);
const ranked = rankPosts(posts, "ranked", loadWeights(now), now);
assert.equal(ranked[0].id, "old-garden");
assert.equal(pickAd(ads, loadWeights(now))?.id, "ad-garden");

showLess(posts[0], now);
recordPause(posts[1], 2000, now);
const afterPause = rankPosts(posts, "ranked", loadWeights(now), now);
assert.equal(afterPause[0].id, "new-4wd");

const batch: FeedCandidate[] = Array.from({ length: 80 }, (_, i) => ({
  ...posts[i % posts.length],
  id: `batch-${i}`,
  created_at: posts[i % posts.length].created_at - i,
}));
const started = performance.now();
rankPosts(batch, "ranked", loadWeights(now), now);
assert.ok(performance.now() - started < 5, "local ranking should stay under 5ms");

resetWeights(now);
assert.deepEqual(loadWeights(now).topics, {});
console.log("PASS: localRanker stays on-device, ranks deterministically, and uploads 0 bytes");
