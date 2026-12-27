#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
./scripts/lint-invariants/check-banned-sdks.sh
./scripts/lint-invariants/check-surveillance-columns.sh
python3 ./scripts/lint-invariants/validate-country.py
python3 ./scripts/lint-invariants/check-region-lock.py
python3 -c '
import tomllib, pathlib
data = tomllib.loads(pathlib.Path("country.toml").read_text())
for code, cfg in data["countries"].items():
    assert cfg["infrastructure"]["data_residency_enforced"] is True, f"{code}: data residency must be true"
    assert len(cfg["infrastructure"]["allowed_cloud_regions"]) >= 1, f"{code}: missing allowed regions"
    assert cfg["tax_and_billing"]["indirect_tax_rate"] >= 0, f"{code}: invalid tax rate"
assert data["default"]["offshore_ip_royalty_rate"] == 0.0, "Offshore IP royalty must be 0.0"
print("PASS: All country.toml sovereignty and zero-royalty invariants verified.")
'
echo "PASS: all local invariant linters"
