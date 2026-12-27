"use client";

import { useEffect, useState } from "react";
import { apiGet, apiSend } from "../../lib/api";

type Report = {
  id: string;
  report_kind: string;
  category: string;
  statutory_basis: string;
  target_kind: string;
  target_id: string;
  revealed_plaintext: string | null;
  verification_status: string;
  visibility: string;
  decision: string | null;
};

type Legal = {
  statutory_only: boolean;
  default_public_action: string;
  statutory_framework: string;
  legal_categories: string[];
  statutory_takedown_categories: string[];
  max_private_e2ee_group_size: number;
  takedown_sla_hours: number;
};

export default function ModerationPage() {
  const [reports, setReports] = useState<Report[]>([]);
  const [legal, setLegal] = useState<Legal | null>(null);
  const [transparency, setTransparency] = useState<Record<string, unknown> | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function refresh() {
    const [queue, compliance, counts] = await Promise.all([
      apiGet<{ items: Report[] }>("/api/v1/moderation/reports"),
      apiGet<Legal>("/api/v1/legal-compliance"),
      apiGet<Record<string, unknown>>("/api/v1/moderation/transparency"),
    ]);
    setReports(queue.items);
    setLegal(compliance);
    setTransparency(counts);
  }

  useEffect(() => {
    refresh().catch((err) =>
      setError(err instanceof Error ? err.message : "Steward review is available to the app owner."),
    );
  }, []);

  async function decide(id: string, decision: string) {
    await apiSend(`/api/v1/moderation/reports/${id}/decide`, "POST", { decision });
    await refresh();
  }

  return (
    <section>
      <h1>Steward statutory review</h1>
      <p className="muted">
        Moderation follows national statute only. There are no corporate community guidelines. Public-surface
        statutory-risk items default to restricted public visibility. Full takedown is reserved for content that statute
        requires to be removed.
      </p>
      {legal && (
        <article className="card">
          <h2>Country compliance</h2>
          <p>{legal.statutory_framework}</p>
          <p className="muted">
            statutory_only={String(legal.statutory_only)} · default action {legal.default_public_action} · E2EE cap{" "}
            {legal.max_private_e2ee_group_size} · SLA {legal.takedown_sla_hours}h
          </p>
          <p className="muted">Categories: {legal.legal_categories.join(", ")}</p>
        </article>
      )}
      {transparency && (
        <article className="card" style={{ marginTop: 12 }}>
          <h2>Transparency counts</h2>
          <pre>{JSON.stringify(transparency, null, 2)}</pre>
        </article>
      )}
      {error && <p>{error}</p>}
      {reports.map((report) => (
        <article className="card" key={report.id} style={{ marginTop: 12 }}>
          <h2>
            {report.report_kind} · {report.category}
          </h2>
          <p className="muted">{report.statutory_basis}</p>
          <p>
            Target {report.target_kind} {report.target_id} · {report.verification_status} · visibility {report.visibility}
          </p>
          {report.revealed_plaintext && <p>Verified plaintext: {report.revealed_plaintext}</p>}
          <p className="muted">Decision: {report.decision ?? "pending"}</p>
          <div className="row">
            <button type="button" onClick={() => decide(report.id, "dismiss")}>
              Dismiss / restore public
            </button>
            <button type="button" onClick={() => decide(report.id, "restrict_public_visibility")}>
              Keep author-only
            </button>
            <button type="button" onClick={() => decide(report.id, "statutory_takedown")}>
              Statutory takedown
            </button>
            <button type="button" onClick={() => decide(report.id, "suspend_room_statutory")}>
              Suspend room
            </button>
          </div>
        </article>
      ))}
    </section>
  );
}
