#!/usr/bin/env bash
# Refreshes data/layouts/ggg/ from the installed game: run it after each game patch.
#
#   scripts/update-layouts.sh [game folder]   (default: the Steam install of Path of Exile 2)
#
# Needs poe_data_tools (reads the game files, read-only): $POE_DATA_TOOLS, else on PATH.
# Steps: dump the WorldAreas and Topologies tables, extract the graph files the campaign
# areas name (with their master.tsi, .fgp and sub-graph files), import them (one JSON per
# area, index.json, stale files removed), check them.
# Works in a temporary folder under ~/.cache and removes it at the end. Safe to re-run.
# When the graphs and the areas are the same as before, index.json keeps its old stamp (the
# date, Steam build and tool it was imported with), so a patch that changes nothing here
# changes no file.
set -euo pipefail

game="${1:-$HOME/.local/share/Steam/steamapps/common/Path of Exile 2}"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

tool="${POE_DATA_TOOLS:-$(command -v poe_data_tools || true)}"
if [[ -z "$tool" || ! -x "$tool" ]]; then
  echo "poe_data_tools not found. Install it with:" >&2
  echo "  cargo install --git https://github.com/adamthedash/poe_data_tools" >&2
  echo "or point POE_DATA_TOOLS at the binary." >&2
  exit 1
fi
if [[ ! -d "$game/Bundles2" ]]; then
  echo "no game install at: $game (expected a Bundles2 folder)" >&2
  exit 1
fi

mkdir -p "$HOME/.cache"
work="$(mktemp -d "$HOME/.cache/poe-batonga-layouts.XXXXXX")"
trap 'rm -rf "$work"' EXIT
pdt() { "$tool" --patch 2 --steam "$game" "$@"; }

echo "1/4 tables"
pdt dump-tables --mode json "$work/tables" data/balance/worldareas.datc64 data/balance/topologies.datc64 2>"$work/log"

echo "2/4 graph files"
# First the graphs the tables name, then what they need in turn (master.tsi, .fgp groups,
# sub-graphs), until nothing is missing. A file that cannot be extracted stops the loop.
mapfile -t graphs < <(node "$repo/scripts/import-topologies.mjs" --list "$work/tables")
need=("${graphs[@]}")
previous=""
while (( ${#need[@]} )); do
  if [[ "${need[*]}" == "$previous" ]]; then
    echo "could not extract: ${need[*]}" >&2
    grep -v 'Extracted file' "$work/log" >&2 || true
    exit 1
  fi
  previous="${need[*]}"
  pdt extract "$work/files" "${need[@]}" 2>>"$work/log"
  mapfile -t need < <(node "$repo/scripts/import-topologies.mjs" --list "$work/tables" "$work/files")
done

# The game has no version file; the Steam build id and update time identify the release.
manifest="$(dirname "$(dirname "$game")")/appmanifest_2694490.acf"
build="$(sed -n 's/^\s*"buildid"\s*"\([0-9]*\)".*/\1/p' "$manifest" 2>/dev/null || true)"
updated="$(sed -n 's/^\s*"LastUpdated"\s*"\([0-9]*\)".*/\1/p' "$manifest" 2>/dev/null || true)"

echo "3/4 import (${#graphs[@]} graphs, $(find "$work/files" -type f | wc -l) files)"
cd "$repo"
cp data/layouts/ggg/index.json "$work/index.before.json" 2>/dev/null || true
node scripts/import-topologies.mjs "$work/tables" "$work/files" \
  ${build:+--game-build "$build"} ${updated:+--game-updated "$updated"} --tool "$("$tool" --version)" | grep -E "^removed|areas, "

# Only the stamp differs (no graph file and no area changed): keep the old index.json.
if [[ -f "$work/index.before.json" ]] &&
  [[ -z "$(git status --porcelain -- data/layouts/ggg ':!data/layouts/ggg/index.json')" ]] &&
  node -e '
    const [a, b] = process.argv.slice(1).map((f) => JSON.parse(require("fs").readFileSync(f, "utf8")));
    process.exit(JSON.stringify(a.areas) === JSON.stringify(b.areas) ? 0 : 1);
  ' "$work/index.before.json" data/layouts/ggg/index.json; then
  stamp() { node -e 'const i = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")); console.log(`build ${i.game?.steamBuild}, imported ${i.imported}`)' "$1"; }
  echo "unchanged: the graphs and areas are the same as at $(stamp "$work/index.before.json") (now build ${build:-?}); index.json kept"
  cp "$work/index.before.json" data/layouts/ggg/index.json
fi

echo "4/4 check"
node --test --test-reporter=tap scripts/import-topologies.test.mjs >"$work/test.log" 2>&1 || { cat "$work/test.log" >&2; exit 1; }
grep -E '^# (pass|fail)' "$work/test.log"
echo "done: data/layouts/ggg/ ($(( $(cat data/layouts/ggg/*.json | wc -c) / 1024 )) KiB)"
