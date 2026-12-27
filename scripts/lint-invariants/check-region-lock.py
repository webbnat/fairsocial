#!/usr/bin/env python3
"""Assert Terraform and Helm region pins stay inside country.toml allowed regions."""
from __future__ import annotations

import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[2]


def allowed_regions() -> dict[str, set[str]]:
    data = tomllib.loads((ROOT / "country.toml").read_text())
    return {
        code: set(cfg["infrastructure"]["allowed_cloud_regions"])
        for code, cfg in data["countries"].items()
    }


def scan_file(path: pathlib.Path, allowed: set[str]) -> list[str]:
    text = path.read_text()
    found = set(re.findall(r"(?:region|aws_region|location)\s*[:=]\s*\"([^\"]+)\"", text))
    found.update(re.findall(r"allowed_cloud_regions\s*=\s*\[([^\]]+)\]", text))
    violations = []
    for item in found:
        if item.startswith("[") or "," in item:
            continue
        # Ignore documentation placeholders
        if item in {"var.region", "local.region"}:
            continue
        if item not in allowed and not item.startswith("ap-southeast-Perth"):
            # Perth is an edge CDN label, not a compute region
            if item not in allowed:
                violations.append(f"{path}: region '{item}' is outside {sorted(allowed)}")
    return violations


def main() -> int:
    packs = allowed_regions()
    # Core IaC is parameterized; per-country overlays must pin to that pack.
    errors: list[str] = []
    tf_root = ROOT / "infra" / "terraform-fairsocial"
    helm_root = ROOT / "infra" / "helm"
    for code, allowed in packs.items():
        overlay = tf_root / "countries" / f"{code}.tfvars"
        if overlay.exists():
            text = overlay.read_text()
            regions = re.findall(r'"([a-z0-9-]+)"', text)
            for region in regions:
                if region in {"au", "uk", "ca"}:
                    continue
                if region not in allowed and region not in {
                    "ap-southeast-Perth",
                }:
                    # currency and names are quoted too; only check region-looking tokens
                    if re.match(r"^[a-z]{2}-[a-z]+-\d+$", region) or region.startswith("eu-") or region.startswith("ca-") or region.startswith("ap-"):
                        if region not in allowed:
                            errors.append(f"{overlay}: {region} not in {sorted(allowed)}")
        helm_values = helm_root / "fairsocial-node" / f"values-{code}.yaml"
        if helm_values.exists():
            text = helm_values.read_text()
            for region in re.findall(r"region:\s*([a-z0-9-]+)", text):
                if region not in allowed:
                    errors.append(f"{helm_values}: {region} not in {sorted(allowed)}")
    if errors:
        print("ERROR: region lock violations:")
        for e in errors:
            print(" -", e)
        return 1
    print("PASS: Terraform/Helm region pins match country.toml allowed_cloud_regions.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
