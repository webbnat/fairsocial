# SovereignNet (`sovereign-net-core`)

Open-source, steward-owned, **zero-surveillance** federated social and encrypted messaging network. Everyday use is free. Local businesses fund the network through **contextual advertising** billed in domestic currency, with GST/VAT, corporate tax reserves, a digital-ad infrastructure levy, and **`$0` offshore IP royalties**.

License: **AGPL-3.0-or-later** plus the Zero-Royalty Steward License addendum in [LICENSE](LICENSE).

## Architecture

```text
                         country.toml  (au / uk / ca packs)
                                  |
          +-----------------------+------------------------+
          |                       |                        |
   apps/web-client        services/sovereign-node     infra/terraform-sovereign
   Next.js UI             Axum + Tokio                region-locked compute
          |                       |                        |
          |         +-------------+--------------+         |
          |         |             |              |         |
   media-cloak-wasm |   activitypub-core   contextual-ad-engine
   archive-migrator |   matrix-mls-engine  local-billing-tax
   zk-social-graph  |                      helm/sovereign-node
                    |
         /.well-known/sovereign-node.json
         Ed25519 steward attestation + residency
```

National nodes (`social.au`, `social.uk`, `social.ca`) discover each other through `/.well-known/sovereign-node.json`, verify steward-ownership signatures, and keep citizen media in the author's home country.

## Invariants

1. **Zero behavioral telemetry** — no dwell, scroll, clickstream, or personality profiles.
2. **Anti-facial-recognition media** — client-side EXIF/PRNU strip + adversarial cloak; media URLs need short-lived capability tokens.
3. **Zero-knowledge graph and E2EE** — XChaCha20-Poly1305 friend lists; MLS-style group messaging with sealed sender; no network-address retention.
4. **Contextual ads and local tax** — auctions keyed only by `(region, topic)`; domestic GST/VAT, levy, corporate reserve, zero royalty.
5. **Country packs** — `scripts/spawn-country-repo.sh` generates `sovereign-net-<cc>` trees.

## Quickstart

```bash
# Rust node (Australia pack by default)
cargo test --workspace --locked
SOVEREIGN_COUNTRY=au cargo run -p sovereign-node
# http://127.0.0.1:8080/.well-known/sovereign-node.json

# Web client
npm install
npm run dev
# http://127.0.0.1:3000

# Privacy / sovereignty gates
./scripts/lint-invariants/run-all.sh
```

## Country-pack deployment

| Pack | Domain | Regions | Currency | Indirect tax | Business ID |
| ---- | ------ | ------- | -------- | ------------ | ----------- |
| `au` | social.au | ap-southeast-2, ap-southeast-4 | AUD | 10% GST | ABN |
| `uk` | social.uk | eu-west-2 | GBP | 20% VAT | Companies House |
| `ca` | social.ca | ca-central-1, ca-west-1 | CAD | 5% GST/HST | CRA BN |

```bash
./scripts/spawn-country-repo.sh au ../sovereign-net-au
cd infra/terraform-sovereign
terraform plan -var-file=countries/au.tfvars
helm upgrade --install sovereign-node infra/helm/sovereign-node -f infra/helm/sovereign-node/values-au.yaml
```

Root [`country.toml`](country.toml) is the CI source of truth. Per-country copies live under [`country-packs/`](country-packs/).

## Steward ownership and zero royalty

A domestic guardian entity holds voting control of each national operating company. Seed capital, if any, is non-voting and capped. The software license charges **no offshore IP royalty**, so advertising profit stays onshore and is taxed locally.

## Repository layout

See [AGENTS.md](AGENTS.md) for the full monorepo map, engineering roles, and CI guardrails.

## Contributing and security

- [CONTRIBUTING.md](CONTRIBUTING.md)
- [SECURITY.md](SECURITY.md)
