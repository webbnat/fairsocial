#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BANNED_COLUMNS="ip_address|dwell_time|scroll_velocity|scroll_depth|psychographic|personality_vector|face_embedding|device_fingerprint"
cd "$ROOT"
if grep -E -i -r "$BANNED_COLUMNS" crates/ services/ 2>/dev/null; then
  echo "ERROR: Prohibited behavioral telemetry or biometric storage identifier detected!"
  exit 1
fi
echo "PASS: Zero surveillance or biometric storage schemas detected."
