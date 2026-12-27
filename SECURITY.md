# Security Policy

## Supported versions

| Version | Supported |
| ------- | --------- |
| 0.1.x   | Yes       |

## Reporting a vulnerability

Please report security issues privately to the maintainers of this repository. Include:

- Affected crate, service, or country pack
- Reproduction steps
- Impact on confidentiality, integrity, residency, or steward-ownership attestation

Do **not** open a public GitHub issue for unpatched vulnerabilities.

We aim to acknowledge reports within 72 hours and to publish a coordinated advisory after a fix is available.

## Scope

In scope:

- Cryptographic misuse in MLS group state, sealed sender, ZK graph encryption, PSI, or capability tokens
- Media cloak bypasses that restore biometric matching
- Surveillance schema or logging regressions
- Federation handshake accepting unsigned or non-steward nodes
- Tax ledger or royalty invariant bypasses
- Region-lock / data-residency IaC escapes

Out of scope:

- Social engineering of end users
- Denial of service against demo in-memory nodes without a privacy impact

## Hard rules for operators

- Do not retain client network addresses in application logs or databases
- Do not disable client-side media cloaking
- Do not add third-party analytics SDKs
- Keep compute, storage, and safety classifiers inside `allowed_cloud_regions`
