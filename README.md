# FairSocial (`fairsocial`)

Open-source, steward-owned, **zero-surveillance** federated social and encrypted messaging network. Everyday use is free. Local businesses fund the network through **contextual advertising** billed in domestic currency, with GST/VAT, corporate tax reserves, a digital-ad infrastructure levy, and **`$0` offshore IP royalties**.

Source: [https://github.com/webbnat/fairsocial](https://github.com/webbnat/fairsocial)

License: **AGPL-3.0-or-later** plus the Zero-Royalty Steward License addendum in [LICENSE](LICENSE).

National instances share `protocol_id = "fairsocial"` while each country pack sets its own `display_name` and optional `local_names` (BCP-47). Australia can present as FairSocial Australia, Canada can present a French local name, and the nodes still federate on the same protocol.

## Architecture

```text
                         country.toml  (au / uk / ca packs)
                                  |
          +-----------------------+------------------------+
          |                       |                        |
   apps/web-client        services/fairsocial-node     infra/terraform-fairsocial
   Next.js UI             Axum + Tokio                region-locked compute
          |                       |                        |
          |         +-------------+--------------+         |
          |         |             |              |         |
   media-cloak-wasm |   activitypub-core   contextual-ad-engine
   archive-migrator |   matrix-mls-engine  local-billing-tax
   zk-social-graph  |   safety-moderation  helm/fairsocial-node
                    |
         /.well-known/fairsocial-node.json
         Ed25519 steward attestation + residency
```

National nodes (`social.au`, `social.uk`, `social.ca`) discover each other through `/.well-known/fairsocial-node.json` and `/.well-known/nodeinfo`, verify steward-ownership signatures and the shared `fairsocial` protocol id, publish their local `display_name`, and keep citizen media in the author's home country.

## Invariants

1. **Zero behavioral telemetry** — no dwell, scroll, clickstream, or personality profiles leave the device. Feed ranking and local-ad choice run in the browser from compact candidate batches.
2. **Anti-facial-recognition media** — client-side EXIF/PRNU strip + adversarial cloak; media URLs need short-lived capability tokens.
3. **Zero-knowledge graph and E2EE** — XChaCha20-Poly1305 friend lists; MLS-style group messaging with sealed sender; no network-address retention. Chat servers store ciphertext and franking tags only.
4. **Contextual ads and local tax** — auctions keyed only by `(region, topic)`; the client picks one local ad from a text candidate list using on-device topic weights; domestic GST/VAT, levy, corporate reserve, zero royalty.
5. **Country packs** — `scripts/spawn-country-repo.sh` generates `fairsocial-<cc>` trees.
6. **Statutory-only safety** — moderation follows `[legal_compliance]` in `country.toml` (`statutory_only = true`). There are no corporate community guidelines. Public posts that may contravene local law default to `restrict_public_visibility`: they are saved, remain visible to the author, and are stored as `author_only` so public feeds, search, and discovery never show them. Full `statutory_takedown` is reserved for content statute requires to be removed.

## Quickstart

```bash
# Rust node (Australia pack by default)
cargo test --workspace --locked
FAIRSOCIAL_COUNTRY=au FAIRSOCIAL_DB_PATH=fairsocial.db cargo run -p fairsocial-node
# http://127.0.0.1:8080/.well-known/fairsocial-node.json

# Web client
npm install
npm run dev
# http://127.0.0.1:3000

# Privacy / sovereignty gates
./scripts/lint-invariants/run-all.sh
```

## Country-pack deployment

| Pack | Display name | Domain | Regions | Currency | Indirect tax | Business ID |
| ---- | ------------ | ------ | ------- | -------- | ------------ | ----------- |
| `au` | FairSocial Australia | social.au | ap-southeast-2, ap-southeast-4 | AUD | 10% GST | ABN |
| `uk` | FairSocial UK | social.uk | eu-west-2 | GBP | 20% VAT | Companies House |
| `ca` | FairSocial Canada | social.ca | ca-central-1, ca-west-1 | CAD | 5% GST/HST | CRA BN |

```bash
./scripts/spawn-country-repo.sh au ../fairsocial-au
cd infra/terraform-fairsocial
terraform plan -var-file=countries/au.tfvars
helm upgrade --install fairsocial-node infra/helm/fairsocial-node -f infra/helm/fairsocial-node/values-au.yaml
```

Root [`country.toml`](country.toml) is the CI source of truth. Per-country copies live under [`country-packs/`](country-packs/).

## Steward ownership and zero royalty

A domestic guardian entity holds voting control of each national operating company. Seed capital, if any, is non-voting and capped. The software license charges **no offshore IP royalty**, so advertising profit stays onshore and is taxed locally.

## Repository layout

See [AGENTS.md](AGENTS.md) for the full monorepo map, engineering roles, and CI guardrails.

## Contributing and security

- [CONTRIBUTING.md](CONTRIBUTING.md)
- [SECURITY.md](SECURITY.md)
