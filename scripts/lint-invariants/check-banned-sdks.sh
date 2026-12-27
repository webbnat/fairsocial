#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BANNED_PACKAGES="firebase|segment|mixpanel|appsflyer|amplitude|google-analytics|facebook-sdk|hotjar|fullstory|datadog-rum"
cd "$ROOT"
if grep -E -i "$BANNED_PACKAGES" Cargo.lock package-lock.json 2>/dev/null; then
  echo "ERROR: Prohibited third-party tracking/analytics SDK detected!"
  exit 1
fi
echo "PASS: Zero banned third-party SDKs found."
