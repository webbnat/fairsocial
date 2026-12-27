"use client";

import { FormEvent, useEffect, useState } from "react";
import { apiGet, apiSend, DEMO_HANDLE } from "../../lib/api";

type Listing = {
  id: string;
  title: string;
  body: string;
  category: string;
  region: string;
  price_label: string;
  seller_handle: string;
  listing_status: string;
};

export default function MarketplacePage() {
  const [items, setItems] = useState<Listing[]>([]);
  const [category, setCategory] = useState("");
  const [region, setRegion] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [form, setForm] = useState({
    title: "",
    body: "",
    category: "auto",
    region: "WA-Perth",
    price_label: "AUD ",
  });

  async function refresh(nextCategory = category, nextRegion = region) {
    const params = new URLSearchParams({ viewer: DEMO_HANDLE });
    if (nextCategory) params.set("category", nextCategory);
    if (nextRegion) params.set("region", nextRegion);
    const data = await apiGet<{ items: Listing[] }>(`/api/v1/marketplace?${params}`);
    setItems(data.items);
  }

  useEffect(() => {
    refresh().catch((err) => setError(err instanceof Error ? err.message : "load failed"));
  }, []);

  async function onCreate(e: FormEvent) {
    e.preventDefault();
    setError(null);
    try {
      await apiSend("/api/v1/marketplace", "POST", { ...form, seller_handle: DEMO_HANDLE });
      setForm({ ...form, title: "", body: "" });
      await refresh();
    } catch (err) {
      setError(err instanceof Error ? err.message : "create failed");
    }
  }

  return (
    <section>
      <h1>Marketplace</h1>
      <p className="muted">Public listings stay in-country. Filter by category and region. No behavioral tracking.</p>
      <form className="card" onSubmit={onCreate}>
        <h2>Create listing</h2>
        <input value={form.title} onChange={(e) => setForm({ ...form, title: e.target.value })} placeholder="Title" required />
        <textarea value={form.body} onChange={(e) => setForm({ ...form, body: e.target.value })} placeholder="Description" required />
        <div className="row">
          <input value={form.category} onChange={(e) => setForm({ ...form, category: e.target.value })} placeholder="Category" />
          <input value={form.region} onChange={(e) => setForm({ ...form, region: e.target.value })} placeholder="Region" />
          <input value={form.price_label} onChange={(e) => setForm({ ...form, price_label: e.target.value })} placeholder="Price" />
        </div>
        <button type="submit">Publish listing</button>
      </form>
      <div className="card" style={{ marginTop: 16 }}>
        <h2>Filter</h2>
        <div className="row">
          <input value={category} onChange={(e) => setCategory(e.target.value)} placeholder="Category" />
          <input value={region} onChange={(e) => setRegion(e.target.value)} placeholder="Region" />
          <button type="button" onClick={() => refresh().catch((err) => setError(String(err)))}>
            Apply filters
          </button>
        </div>
      </div>
      {error && <p>{error}</p>}
      {items.map((item) => (
        <article className="card" key={item.id} style={{ marginTop: 12 }}>
          <h2>{item.title}</h2>
          <p>{item.body}</p>
          <p className="muted">
            {item.price_label} · {item.region} · {item.category} · {item.listing_status}
          </p>
          <p className="muted">Seller: {item.seller_handle}</p>
          {item.listing_status !== "sold" && (
            <button
              type="button"
              onClick={async () => {
                await apiSend(`/api/v1/marketplace/${item.id}`, "PATCH", { listing_status: "sold" });
                await refresh();
              }}
            >
              Mark sold
            </button>
          )}
        </article>
      ))}
    </section>
  );
}
