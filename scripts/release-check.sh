#!/usr/bin/env bash
# The release-day check: run it after each game patch (and on 1.0's day), before playing.
#
#   npm run release:check [-- game folder]   (default: the Steam install of Path of Exile 2)
#
# Needs poe_data_tools (reads the game files, read-only): $POE_DATA_TOOLS, else on PATH.
# In order, without stopping at the first difference:
#   1. layouts       scripts/update-layouts.sh (data/layouts/ggg/)
#   2. quest states  dump Quest and QuestStates, scripts/import-quest-states.mjs
#                    (data/quests/states.json, which the quest-tracker reading ticks by)
#   3. triggers      scripts/check-triggers.sh (each npcLine against the dialogue tables)
#   4. areas         scripts/check-areas.mjs (each route's zone id, name and level; each way's
#                    from and door against WorldAreas and the graphs)
#   5. node tests    node --test scripts/
#   6. cargo tests   cargo test in src-tauri (screen conditions against data/quests/states.json)
# Ends with one list: what changed under data/ and which steps failed, with their lines; exit
# code 1 when anything changed or failed. What to do with each kind: PLAN.md, "Release day".
# Works in a temporary folder under ~/.cache and removes it at the end. Safe to re-run; to
# throw away what it wrote under data/: git checkout -- data/
set -uo pipefail

game="${1:-$HOME/.local/share/Steam/steamapps/common/Path of Exile 2}"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo"

tool="${POE_DATA_TOOLS:-$(command -v poe_data_tools || true)}"
if [[ -z "$tool" || ! -x "$tool" ]]; then
  echo "poe_data_tools not found. Install it with:" >&2
  echo "  cargo +nightly install --git https://github.com/adamthedash/poe_data_tools" >&2
  echo "or point POE_DATA_TOOLS at the binary." >&2
  exit 1
fi
if [[ ! -d "$game/Bundles2" ]]; then
  echo "no game install at: $game (expected a Bundles2 folder)" >&2
  exit 1
fi
export POE_DATA_TOOLS="$tool"

mkdir -p "$HOME/.cache"
work="$(mktemp -d "$HOME/.cache/poe-batonga-release.XXXXXX")"
trap 'rm -rf "$work"' EXIT

dirty="$(git status --porcelain -- data)"
if [[ -n "$dirty" ]]; then
  echo "note: data/ already had changes before this run; they show in the list below too:"
  echo "$dirty" | sed 's/^/  /'
fi

started=$SECONDS
failed=()
declare -A detail

# step <n> <name> <pattern of the lines that say what failed> <command...>
step() {
  local n="$1" name="$2" pattern="$3"
  shift 3
  local log="$work/step$n.log" t=$SECONDS
  printf '%s/6 %-13s ' "$n" "$name"
  if "$@" >"$log" 2>&1; then
    echo "ok ($((SECONDS - t)) s)"
  else
    echo "FAILED ($((SECONDS - t)) s)"
    failed+=("$name")
    local lines
    lines="$(grep -E "$pattern" "$log" | head -40)"
    [[ -n "$lines" ]] || lines="$(tail -20 "$log")"
    detail["$name"]="$lines"
  fi
}

quest_states() {
  "$tool" --patch 2 --steam "$game" dump-tables --mode json "$work/tables" \
    data/balance/quest.datc64 data/balance/queststates.datc64 data/balance/worldareas.datc64 \
    2>"$work/dump.log" || { cat "$work/dump.log"; return 1; }
  node scripts/import-quest-states.mjs "$work/tables"
}

check_areas() {
  [[ -f "$work/tables/data/balance/worldareas.datc64.json" ]] || {
    echo "error: no WorldAreas dump (step 2 could not read the game's tables)"
    return 1
  }
  node scripts/check-areas.mjs "$work/tables"
}

step 1 layouts '(^could not|error|Error|^not ok|^# fail [1-9])' scripts/update-layouts.sh "$game"
step 2 "quest states" '(error|Error|panicked)' quest_states
step 3 triggers '^error:' scripts/check-triggers.sh "$game"
step 4 areas '^error:' check_areas
step 5 "node tests" '^(not ok|✖)|(Error|Expected|actual|expected)' node --test scripts/
step 6 "cargo tests" '(^test .* FAILED|panicked at|^error(\[|:))' cargo test --manifest-path src-tauri/Cargo.toml

changed="$(git status --porcelain -- data)"
echo
echo "release check: $((SECONDS - started)) s, game build $(sed -n 's/^\s*"buildid"\s*"\([0-9]*\)".*/\1/p' "$(dirname "$(dirname "$game")")/appmanifest_2694490.acf" 2>/dev/null || echo '?')"
if [[ -z "$changed" && ${#failed[@]} -eq 0 ]]; then
  echo "all green: data/ unchanged, every check passed"
  exit 0
fi
if [[ -n "$changed" ]]; then
  echo
  echo "changed under data/ (git diff -- data/ shows how; git checkout -- data/ keeps the old):"
  echo "$changed" | sed 's/^/  /'
  git diff --stat -- data | tail -1 | sed 's/^/  /'
fi
for name in "${failed[@]}"; do
  echo
  echo "failed: $name"
  echo "${detail[$name]}" | sed 's/^/  /'
done
echo
echo "what to do with each kind: PLAN.md, \"Release day\""
exit 1
