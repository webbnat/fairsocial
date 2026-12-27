#!/usr/bin/env bash
# Scaffold a standalone national repository from sovereign-net-core.
# Usage: ./scripts/spawn-country-repo.sh au|uk|ca [output-dir]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CODE="${1:-}"
OUT="${2:-}"

if [[ -z "$CODE" ]]; then
  echo "usage: $0 au|uk|ca [output-dir]" >&2
  exit 1
fi

PACK="$ROOT/country-packs/$CODE/country.toml"
if [[ ! -f "$PACK" ]]; then
  echo "unknown country pack: $CODE" >&2
  exit 1
fi

if [[ -z "$OUT" ]]; then
  OUT="$ROOT/../sovereign-net-$CODE"
fi

mkdir -p "$OUT"
# Copy core sources without VCS metadata or build artifacts.
tar -C "$ROOT" \
  --exclude .git \
  --exclude target \
  --exclude node_modules \
  --exclude .next \
  -cf - . | tar -C "$OUT" -xf -

cp "$PACK" "$OUT/country.toml"
mkdir -p "$OUT/country-packs/$CODE"
cp "$PACK" "$OUT/country-packs/$CODE/country.toml"

DOMAIN="$(python3 - <<PY
import tomllib, pathlib
data = tomllib.loads(pathlib.Path("$PACK").read_text())
print(data["countries"]["$CODE"]["primary_domain"])
PY
)"

cat > "$OUT/README.md" <<EOF
# sovereign-net-$CODE

National SovereignNet deployment for \`$DOMAIN\`.

This repository was generated from \`sovereign-net-core\` using \`country.toml\`.
Data residency, tax, and steward-ownership settings are pinned to the $CODE pack.

## Run

\`\`\`bash
SOVEREIGN_COUNTRY=$CODE cargo run -p sovereign-node
\`\`\`
EOF

echo "Spawned $OUT for country $CODE ($DOMAIN)"
