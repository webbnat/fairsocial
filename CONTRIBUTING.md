# Contributing to SovereignNet

Thank you for helping build a zero-surveillance, steward-owned social and messaging network.

## Invariants

Every change must preserve the five invariants in [AGENTS.md](AGENTS.md):

1. Zero behavioral telemetry
2. Anti-facial-recognition media cloaking and signed media capability tokens
3. Zero-knowledge social graph and E2EE messaging with no network-address retention
4. Contextual ads, domestic tax, and `$0` offshore IP royalties
5. Country-pack generation from `country.toml`

Pull requests that introduce banned analytics SDKs, surveillance column names, or cross-border data residency violations will fail CI.

## Development

```bash
# Rust workspace
cargo test --workspace --locked

# Privacy and sovereignty gates
./scripts/lint-invariants/run-all.sh

# Web client
npm install
npm run typecheck --workspace apps/web-client
npm run build --workspace apps/web-client
```

## License headers

Source files should carry:

```text
SPDX-License-Identifier: AGPL-3.0-or-later
```

By contributing you agree that your work is licensed under AGPL-3.0-or-later plus the Zero-Royalty Steward License addendum in [LICENSE](LICENSE).

## Security

Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md). Do not file public issues for unpatched cryptographic or privacy bugs.
