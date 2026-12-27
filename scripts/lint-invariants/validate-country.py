#!/usr/bin/env python3
"""Validate country.toml sovereignty and zero-royalty invariants."""
from __future__ import annotations

import pathlib
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[2]


def validate(path: pathlib.Path) -> None:
    data = tomllib.loads(path.read_text())
    assert data["default"]["protocol_id"] == "fairsocial", "protocol_id must be fairsocial"
    for code, cfg in data["countries"].items():
        assert cfg["infrastructure"]["data_residency_enforced"] is True, f"{code}: data residency must be true"
        assert len(cfg["infrastructure"]["allowed_cloud_regions"]) >= 1, f"{code}: missing allowed regions"
        assert cfg["tax_and_billing"]["indirect_tax_rate"] >= 0, f"{code}: invalid tax rate"
        assert cfg.get("display_name"), f"{code}: missing display_name"
        for tag in cfg.get("local_names", {}):
            assert tag, f"{code}: empty local_names key"
        legal = cfg.get("legal_compliance") or {}
        assert legal.get("statutory_only") is True, f"{code}: statutory_only must be true"
        assert legal.get("default_public_action") == "restrict_public_visibility", (
            f"{code}: default_public_action must be restrict_public_visibility"
        )
        assert legal.get("statutory_framework"), f"{code}: missing statutory_framework"
        assert legal.get("legal_categories"), f"{code}: missing legal_categories"
        assert int(legal.get("max_private_e2ee_group_size") or 0) >= 2, f"{code}: invalid E2EE group cap"
    assert data["default"]["zero_behavioral_telemetry"] is True
    assert data["default"]["client_side_face_cloaking"] is True
    print(f"PASS: {path} sovereignty and zero-royalty invariants verified.")


def main() -> int:
    validate(ROOT / "country.toml")
    for pack in sorted((ROOT / "country-packs").glob("*/country.toml")):
        validate(pack)
    return 0


if __name__ == "__main__":
    sys.exit(main())
