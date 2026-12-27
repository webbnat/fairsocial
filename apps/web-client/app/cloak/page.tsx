"use client";

import { useState } from "react";
import { cloakFile } from "../../lib/cloak";

export default function CloakPage() {
  const [preview, setPreview] = useState<{ originalUrl: string; cloakedUrl: string; psnr: number } | null>(null);
  const [error, setError] = useState<string | null>(null);

  return (
    <section>
      <h1>Photo cloak preview</h1>
      <p className="muted">
        Production clients run <code>media-cloak-wasm</code> before upload: metadata is dropped, sensor residual is
        suppressed, and adversarial pixels are applied. This page demonstrates the same pipeline in the browser.
      </p>
      <input
        type="file"
        accept="image/*"
        onChange={async (e) => {
          const file = e.target.files?.[0];
          if (!file) return;
          try {
            setError(null);
            setPreview(await cloakFile(file));
          } catch (err) {
            setError(err instanceof Error ? err.message : "cloak failed");
          }
        }}
      />
      {error && <p>{error}</p>}
      {preview && (
        <div className="row">
          <figure>
            <img src={preview.originalUrl} alt="Original preview" width={280} />
            <figcaption className="muted">Local original</figcaption>
          </figure>
          <figure>
            <img src={preview.cloakedUrl} alt="Cloaked preview" width={280} />
            <figcaption className="muted">Cloaked · PSNR {preview.psnr.toFixed(1)} dB</figcaption>
          </figure>
        </div>
      )}
    </section>
  );
}
