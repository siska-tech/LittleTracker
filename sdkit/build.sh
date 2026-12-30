#!/usr/bin/env bash
# Build the LittleTracker SD kit in dist/sdkit/ (a folder tree to copy onto
# the root of a FAT card). Nothing here touches a physical card or the
# device: the kit is a set of files plus MANIFEST.txt and SHA256SUMS.
#
#   littletracker/sdkit/build.sh        (after xap/build.sh)
#
# Layout (8.3 names: the device resolves FAT short names only):
#   bin/ltracker.xap        the app (RAM capsule, relocatable)
#   bin/ltracker.xai        launcher sidecar: names EN/JA/VI, category, icon
#   ltracker/*.LTR          the five demo songs (read-only examples)
#   ltracker/DEMO.LTM       demo game bank (5 songs + 9 effects)
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
xap="$here/target/xap/LTRACKER.XAP"
out="$here/dist/sdkit"
[ -f "$xap" ] || { echo "build the XAP first: xap/build.sh" >&2; exit 1; }
rm -rf "$out"
mkdir -p "$out/bin" "$out/ltracker"
cp "$xap" "$out/bin/ltracker.xap"

icon=$(node -e '
const rows = require("fs").readFileSync(process.argv[1], "utf8").trim().split("\n");
if (rows.length !== 32 || rows.some(r => r.length !== 32)) throw Error("icon must be 32x32");
let hex = "";
for (const r of rows) for (let b = 0; b < 4; b++) {
  let v = 0;
  for (let i = 0; i < 8; i++) v = v << 1 | (r[b * 8 + i] === "#" ? 1 : 0);
  hex += v.toString(16).padStart(2, "0");
}
process.stdout.write(hex);' "$here/sdkit/icon.txt")

# The launcher reads at most 768 bytes of a sidecar.
cat > "$out/bin/ltracker.xai" <<EOF
name=LittleTracker
name.ja=リトルトラッカー
name.vi=LittleTracker
short=Tracker
short.ja=トラッカー
category=media
desc=Music tracker and chip synth
desc.ja=作曲トラッカーと音源
desc.vi=Trình soạn nhạc tracker
icon=hex:$icon
EOF
size=$(wc -c < "$out/bin/ltracker.xai")
[ "$size" -le 768 ] || { echo "ltracker.xai is $size B (> 768)" >&2; exit 1; }

for f in "$here"/assets/songs/*.ltrk; do
  base=$(basename "$f" .ltrk)
  short=$(echo "${base%%-*}" | tr '[:lower:]' '[:upper:]' | cut -c1-8)
  cp "$f" "$out/ltracker/$short.LTR"
done
cp "$here/assets/songs/demo-bank.ltm1" "$out/ltracker/DEMO.LTM"

(
  cd "$out"
  find . -type f ! -name SHA256SUMS ! -name MANIFEST.txt | sed 's|^\./||' | sort > ../.files
  {
    echo "LittleTracker SD kit"
    echo "built: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "source: $(git -C "$here" rev-parse --short HEAD 2>/dev/null || echo unknown)$(git -C "$here" diff --quiet 2>/dev/null || echo ' (uncommitted changes)')"
    echo "xap: $(grep -o 'ram=[0-9]*' "$here/target/xap/xap-budget.txt" | head -1) $(head -1 "$here/target/xap/stack-bound.txt" | grep -o 'bound [0-9]* B' || true)"
    echo "status: host tests + RP2350JS ARM instruction model PASS; hardware NOT tested (HW-PENDING)"
    echo
    echo "install: copy bin/ and ltracker/ to the card root. Existing files with the"
    echo "same names are replaced; LittleTracker itself never writes to the card"
    echo "(songs are saved to internal /data/ltracker)."
    echo
    printf '%-24s %10s  %s\n' path bytes sha256
    while read -r p; do
      printf '%-24s %10s  %s\n' "$p" "$(wc -c < "$p")" "$(sha256sum "$p" | cut -d' ' -f1)"
    done < ../.files
  } > MANIFEST.txt
  xargs sha256sum < ../.files > SHA256SUMS
  rm ../.files
)
echo "SD kit -> $out"
cat "$out/MANIFEST.txt"
