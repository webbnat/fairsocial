# Federation e2e

`activitypub-core` and `fairsocial-node` tests verify:

- `/.well-known/fairsocial-node.json` steward attestation, `protocol_id`, and local `display_name`
- `/.well-known/nodeinfo` and `/nodeinfo/2.0` protocol linking
- AU ↔ UK handshake acceptance across different national display names
- Tampered guardian entity rejection
- Cross-border media residency stays in the author's country
