# Adversarial privacy tests

Workspace tests cover:

- `media-cloak-wasm`: metadata strip, perturbation, matcher cosine drop, capability token expiry
- `zk-social-graph`: server dump contains ciphertext only
- `contextual-ad-engine` + `local-billing-tax`: aggregate impressions and accurate GST/levy/royalty ledger
- `archive-migrator-wasm`: tracker strip, photo cloak, PSI without raw contact books

Run:

```bash
cargo test --workspace --locked
```
