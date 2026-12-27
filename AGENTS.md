# AGENTS.md — FairSocial Multi-Agent Software Engineering & Country-Deployment Orchestration

## 1. Mission & Architectural Invariants
This repository (`fairsocial`) is engineered by an autonomous multi-agent software development team to build a **zero-surveillance, federated alternative to Facebook, Instagram, and WhatsApp** that enforces **country-level data residency** and **local corporate tax compliance**.

Every AI agent contributing code, infrastructure, or tests MUST strictly enforce these five invariants:
1. **Zero Behavioral Telemetry:** No database schema, API route, or client event may record dwell time, scroll velocity, clickstreams, emotional sentiment, or behavioral ad profiles.
2. **Anti-Facial Recognition & Anti-Scraping:** All user-uploaded media must pass through `/crates/media-cloak-wasm` on-device (stripping EXIF/PRNU camera fingerprints and injecting imperceptible adversarial facial-embedding perturbations) before upload. All media URLs require short-lived signed capability tokens.
3. **Zero-Knowledge Social Graph & E2EE Messaging:** Friend lists, group rosters, and private metadata are encrypted client-side (`XChaCha20-Poly1305`). Messaging uses Matrix + IETF MLS (`RFC 9420`) with Sealed Sender and zero IP logging.
4. **Contextual Ad & Local Tax Sovereignty:** Ads are matched strictly to static regional/topic boards with aggregate-only impression counts. All ad revenue is billed domestically in local currency with local GST/VAT, corporate tax reserves, and `$0` offshore IP royalties (`AGPLv3 + Zero-Royalty Steward License`).
5. **Automated Country-Pack Generation:** The core repository generates standalone, executable national GitHub repositories (`fairsocial-au`, `fairsocial-uk`, `fairsocial-ca`, etc.) parameterized by `country.toml`.

---

## 2. Multi-Agent Engineering Team Roles & Ownership

| Agent Role | Workspace Scope | Core Responsibilities & Deliverables |
| :--- | :--- | :--- |
| **1. Chief Architect & CI Gatekeeper** | `/`, `/.github/workflows/`, `/scripts/lint-invariants/` | Maintains monorepo structure, `AGPLv3 + Steward` license headers, and automated CI/CD gates blocking third-party SDKs, IP logging, or cross-border data leaks. |
| **2. Cryptography & ZK Engineer** | `/crates/matrix-mls-engine`, `/crates/zk-social-graph`, `/crates/media-cloak-wasm` | Implements IETF MLS (`OpenMLS`) group E2EE (up to 50k members), Sealed Sender, `XChaCha20-Poly1305` encrypted friend graphs, PSI contact matching, and adversarial face cloaking. |
| **3. Federation & Backend Engineer** | `/crates/activitypub-core`, `/services/fairsocial-node` | Implements ActivityPub S2S/C2S (feeds, carousels, groups, events, marketplace) and cross-country federation discovery/trust-list verification in Rust (`Axum` + `Tokio`). |
| **4. FinTech, Tax & Contextual Ad Engineer** | `/crates/contextual-ad-engine`, `/crates/local-billing-tax` | Builds zero-PII contextual ad slot auctions and country-specific tax ledgers (ABN/Companies House validation, GST/VAT calculation, digital ad levy accounting). |
| **5. Client & Legacy Migration Engineer** | `/apps/web-client`, `/apps/mobile-kmp`, `/crates/archive-migrator-wasm` | Builds unified UI and local in-browser WASM parsers importing Facebook, Instagram, and WhatsApp ZIP exports without uploading raw archives. |
| **6. DevOps & Sovereign IaC Engineer** | `/infra/terraform-fairsocial`, `/infra/helm/`, `/scripts/spawn-country-repo.sh` | Generates Terraform/Helm deployments pinned to domestic cloud regions and automates scaffolding of national GitHub template repositories. |
| **7. Adversarial QA & Security Auditor** | `/tests/adversarial/`, `/tests/federation-e2e/` | Runs automated facial-recognition evasion tests (`ArcFace`), simulated server-seizure database dump checks, and multi-country federation integration tests. |

---

## 3. Repository Structure (`fairsocial` -> National GitHub Repos)

```text
fairsocial/
├── AGENTS.md                          # Multi-agent orchestration & invariant rules
├── Cargo.toml                         # Rust workspace root
├── package.json                       # Turborepo client workspace
├── country-packs/                     # Sovereign national configuration templates
│   ├── country.schema.json            # JSON Schema validating all country packs
│   ├── au/country.toml                # Australia (ap-southeast-2, AUD, 10% GST, ABN, eSafety)
│   ├── uk/country.toml                # United Kingdom (eu-west-2, GBP, 20% VAT, Companies House)
│   └── ca/country.toml                # Canada (ca-central-1, CAD, GST/HST, PIPEDA)
├── crates/
│   ├── activitypub-core/              # Social feeds, carousels, groups, events, marketplace
│   ├── matrix-mls-engine/             # E2EE 1:1 & group messaging (RFC 9420) + Sealed Sender
│   ├── media-cloak-wasm/              # Client-side EXIF/PRNU strip + adversarial face cloaking
│   ├── archive-migrator-wasm/         # Client-side Meta/WhatsApp ZIP archive importer + PSI
│   ├── zk-social-graph/               # Client-encrypted friend lists & group memberships
│   ├── contextual-ad-engine/          # Zero-tracking regional/topic contextual ad slots
│   ├── local-billing-tax/             # Domestic currency billing, GST/VAT, corporate tax & ad levy
│   └── safety-moderation/             # Statutory-only screening, franking, steward decisions
├── services/
│   └── fairsocial-node/                # Unified Rust binary orchestrating all backend crates
├── apps/
│   └── web-client/                    # TypeScript/React/Next.js frontend loading WASM modules
├── infra/
│   └── terraform-fairsocial/           # Region-locked domestic cloud & bare-metal IaC
└── .github/workflows/
    ├── privacy-and-sovereignty-ci.yml # Enforces zero-SDK, zero-telemetry & region-lock gates
    └── spawn-country-repo.yml         # Automatically generates/updates fairsocial-<cc> repos
```

---

## 4. Cross-Country Federation Discovery & Trust Governance
National GitHub deployments (`social.au`, `social.uk`, `social.ca`) interoperate without a central controller using a **Decentralized Sovereign Trust Registry**:
1. **DNS-Based Discovery (`/.well-known/fairsocial-node.json` and `/.well-known/nodeinfo`):** Each national node publishes its ActivityPub/Matrix endpoints, public signing keys, Steward-Ownership attestation hash, domestic data-residency certificate, shared `protocol_id = "fairsocial"`, and the country pack `display_name` / `local_names`.
2. **Mutual Federation Handshake:** When `@alice@social.au` follows `@bob@social.uk`, `social.au` verifies `social.uk`'s steward-ownership signature and matching FairSocial protocol id (confirming it is not a surveillance data-broker node) before establishing an encrypted S2S federation channel. Local brand names may differ; the protocol id must match.
3. **Edge Media Caching & Domestic Law Filtering:** Cross-border media remains stored in the author's home country and is cached temporarily at the receiving country's edge CDN with signed capability tokens, while each national node applies its own statutory `[legal_compliance]` filter locally. Public-surface screening is law-only (`statutory_only = true`). Default public action is `restrict_public_visibility` (`author_only`); statutory takedown is reserved for content the statute requires to be removed. E2EE chats are not scanned; members may file cryptographically franked reports.

---

## 5. Automated CI/CD Privacy & Sovereignty Guardrails (`.github/workflows/privacy-and-sovereignty-ci.yml`)
Every pull request across `fairsocial` and all generated national repositories must pass these automated checks before merge:
- **SDK & Dependency Audit (`cargo deny` + `npm audit`):** Fails build if any known ad-tech, telemetry, or analytics package (`firebase`, `segment`, `mixpanel`, `appsflyer`, `google-analytics`, `sentry` external SaaS) appears in lockfiles.
- **Schema & Log Linter:** Static AST check scanning SQL migrations and Rust structs for forbidden columns (`ip_address`, `dwell_time`, `scroll_depth`, `user_agent_fingerprint`, `ad_profile_id`).
- **Terraform Region-Lock Assertion:** `opa eval` (Open Policy Agent) verifies that every S3 bucket, database instance, and GPU node in `infra/terraform-fairsocial` is pinned strictly to `country.toml -> [infrastructure] allowed_cloud_regions`.
- **Adversarial Face-Cloak Verification:** CI runs an offline facial-embedding model against sample images processed by `media-cloak-wasm` and fails if cosine similarity to the uncloaked face exceeds `0.25`.
