#!/usr/bin/env bash
# Writes the data folder of a released version: builds that version's `steno` CLI from its tag
# and plays the same made-up scenario with it, then keeps what it wrote under
# `fixtures/data-folders/<tag>/`:
#
#   - `steno.db` (`khairan.db` from v2.0.0): the sample daily (`steno simulate`, fake agent: transcript, report, decisions,
#     actions), one action marked done, a note, a named speaker, a second meeting marked
#     confidential, a project holding the daily (from v0.6.0), team settings changed from their
#     defaults (`team-settings.toml`), notes outside meetings (from v1.2.0), and from v2.0.0 their
#     folders, an image, an earlier text, the note of the day, a template, and the trash, and from
#     v2.1.0 the settings of « Dicter ici »;
#   - `files/` (from v2.0.0): the image attached to one of the notes, as the app keeps it;
#   - `daily.steno` (`daily.khairan` from v2.0.0): the daily exported as a shared file with its
#     transcript (from v0.9.0);
#   - `device-sync.json` (from v2.0.0): what its devices say to the user's other devices, the fixture
#     of that tag (`docs/contracts.md` §10, Between versions);
#   - `wrist.json` (once the tag has the phone app): what its phone app and its watch apps say to each
#     other, the fixture of that tag (§12, Between versions).
#
#   fixtures/data-folders/generate.sh v0.12.0 [v0.13.0 …]
#
# Run it for each release (RELEASING.md), from a clone that has the tag, on macOS or Linux, with
# `sqlite3`, `curl` and `python3`. A folder is written once and never regenerated: it stands for
# what users of that version have on disk. `crates/khairan-cli/tests/data_folders.rs` opens every
# folder here with the current core, and `versions_tests` (khairan-core) reads every `device-sync.json`; the tests
# of the phone app and of both watch apps read every `wrist.json`.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
[ $# -gt 0 ] || { echo "usage: $0 <tag>…" >&2; exit 2; }
for tool in sqlite3 curl python3 cargo; do
  command -v "$tool" >/dev/null || { echo "$tool is needed" >&2; exit 1; }
done

work=$(mktemp -d "${TMPDIR:-/tmp}/steno-data-folders.XXXXXX")
# Builds of successive tags share their dependencies.
target="${CARGO_TARGET_DIR:-$work/target}"
server=""
cleanup() {
  [ -n "$server" ] && kill "$server" 2>/dev/null || true
  for wt in "$work"/src-*; do
    [ -d "$wt" ] && git -C "$root" worktree remove --force "$wt" >/dev/null 2>&1 || true
  done
  rm -rf "$work"
}
trap cleanup EXIT

token="data-folders-0123456789abcdef0123456789"

for tag in "$@"; do
  dest="$here/$tag"
  if [ -e "$dest" ]; then
    echo "$dest exists: a released version's folder is never regenerated" >&2
    exit 1
  fi
  git -C "$root" rev-parse -q --verify "refs/tags/${tag}^{commit}" >/dev/null \
    || { echo "no tag ${tag} in this clone (git fetch --tags)" >&2; exit 1; }

  src="$work/src-$tag"
  git -C "$root" worktree add --quiet --detach "$src" "refs/tags/${tag}"
  echo "building steno ${tag}…" >&2
  cli_pkg="steno-cli"
  [ -d "$src/crates/khairan-cli" ] && cli_pkg="khairan-cli"
  # Never the program of another tag, built in the same folder under the other name.
  rm -f "$target/debug/steno" "$target/debug/khairan"
  (cd "$src" && CARGO_TARGET_DIR="$target" cargo build --quiet -p "$cli_pkg")

  home="$work/home-$tag"
  mkdir -p "$home"
  # Sténo 1.x writes `steno.db`, Khairan (2.0 and later) `khairan.db`: known once it has run.
  db="$home/khairan.db"
  cli_bin="$target/debug/steno"
  [ -x "$target/debug/khairan" ] && cli_bin="$target/debug/khairan"
  # The version's own fake agents, a PATH without any real agent CLI, French.
  cli=(env -i HOME="$home" PATH="$src/fixtures/fake-bin:/usr/bin:/bin" STENO_HOME="$home"
    STENO_SERVE_TOKEN="$token" LANGUAGE=fr LANG=C.UTF-8 RUST_LOG=warn "$cli_bin")
  run() { "${cli[@]}" "$@"; }
  sql() { sqlite3 "$db" "$1"; }
  has_table() { [ "$(sql "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = '$1'")" = 1 ]; }
  # The id of what an API command has just made.
  new_id() { python3 -c 'import json, sys; print(json.load(sys.stdin)["id"])'; }

  run simulate "$src/fixtures/daily-45min.jsonl" --timeout 600 >/dev/null
  [ -f "$db" ] || db="$home/steno.db"
  run simulate "$here/confidential-meeting.jsonl" --timeout 600 >/dev/null
  run settings import "$here/team-settings.toml" >/dev/null
  daily=$(sql "SELECT id FROM meetings WHERE title = 'Daily CYGNE'")
  other=$(sql "SELECT id FROM meetings WHERE title = 'Point budget Brindille'")
  [ -n "$daily" ] && [ -n "$other" ] || { echo "${tag}: the meetings were not recorded" >&2; exit 1; }

  # What the app does through its API, on the version's own HTTP server. Not started with `run`:
  # `$!` would be the shell that waits for it, and `kill` would leave the server running for good.
  port=$((20000 + RANDOM % 20000))
  "${cli[@]}" serve --port "$port" >"$work/serve-$tag.log" 2>&1 &
  server=$!
  api() {
    curl -sS --fail-with-body -H "x-steno-token: $token" -H 'content-type: application/json' \
      -d "$2" "http://127.0.0.1:$port/api/invoke/$1"
  }
  for _ in $(seq 100); do api list_meetings '{}' >/dev/null 2>&1 && break; sleep 0.2; done
  api set_confidential "{\"id\":\"$other\",\"on\":true}" >/dev/null
  action=$(sql "SELECT min(id) FROM actions WHERE meeting_id = '$daily'")
  api set_action_status "{\"id\":$action,\"status\":\"done\"}" >/dev/null
  api add_note "{\"meetingId\":\"$daily\",\"text\":\"Relancer Paul sur la reprise des données.\"}" >/dev/null
  api rename_speaker "{\"meetingId\":\"$daily\",\"label\":\"Eux\",\"displayName\":\"Marie\"}" >/dev/null
  if has_table projects; then
    project=$(api create_project '{"name":"Brindille"}' | new_id)
    api set_meeting_project "{\"meetingId\":\"$daily\",\"projectId\":$project}" >/dev/null
  fi
  # Notes outside meetings, from the version that brought them (v1.2.0): one in the project,
  # tagged, citing the daily and a person; one citing the confidential meeting, which makes
  # it confidential.
  if has_table memos; then
    body="Suite du [Daily CYGNE](steno:meeting/$daily) : voir avec [Marie](steno:person/marie) pour la reprise.\n\n- [ ] Relire le verrou de créneau"
    notebook=$(api create_memo "{\"title\":\"Carnet Brindille\",\"body\":\"$body\",\"projectId\":$project}" | new_id)
    api set_memo_tags "{\"id\":$notebook,\"tags\":[\"suivi\"]}" >/dev/null
    api create_memo "{\"title\":\"Budget à revoir\",\"body\":\"Chiffres du [point budget](steno:meeting/$other).\"}" >/dev/null
  fi
  # What v2.0.0 brought: a folder of notes inside another; in it, a pinned note that cites the
  # notebook, with an image and an earlier text (`replacing`: kept at once); a template made from
  # it; the note of the day; a note and a planned meeting in the trash; an action the user corrected.
  if has_table memo_folders; then
    folder=$(api create_memo_folder "{\"name\":\"Reprise\",\"projectId\":$project}" | new_id)
    inner=$(api create_memo_folder "{\"name\":\"Ateliers\",\"parentId\":$folder}" | new_id)
    memo=$(api create_memo "{\"title\":\"Atelier du lundi\",\"body\":\"Premier jet.\",\"folderId\":$inner}" | new_id)
    dot="iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
    image=$(api add_memo_file "{\"memoId\":$memo,\"name\":\"plan.png\",\"dataBase64\":\"$dot\"}" | new_id)
    body="Suite du [Carnet Brindille](steno:note/$notebook).\n\n![plan.png](steno:file/$image)"
    api update_memo "{\"id\":$memo,\"body\":\"$body\",\"replacing\":\"restore\"}" >/dev/null
    api set_memo_pinned "{\"id\":$memo,\"pinned\":true}" >/dev/null
    api save_note_template "{\"memoId\":$memo,\"name\":\"Atelier\"}" >/dev/null
    api add_day_note_line '{"text":"Rappeler Marie pour la reprise."}' >/dev/null
    memo=$(api create_memo '{"title":"Idée abandonnée","body":"Un atelier par semaine."}' | new_id)
    api delete_memo "{\"id\":$memo}" >/dev/null
    planned=$(api plan_meeting '{"title":"Point annulé","scheduledAt":"2026-12-01T10:00:00+01:00"}' | new_id)
    api add_note "{\"meetingId\":\"$planned\",\"text\":\"Reporté à janvier.\"}" >/dev/null
    api trash_meeting "{\"id\":\"$planned\"}" >/dev/null
    action=$(sql "SELECT max(id) FROM actions WHERE meeting_id = '$daily'")
    api update_action "{\"id\":$action,\"owner\":\"Paul\",\"due\":\"2026-12-04\"}" >/dev/null
  fi
  # What v2.1.0 brought: the settings of « Dicter ici » (its keys, how it writes, a copy in the notes).
  settings=$(api get_settings '{}')
  if grep -q '"dictate_here"' <<<"$settings"; then
    api save_settings "$(python3 -c '
import json, sys
settings = json.load(sys.stdin)
settings["audio"]["shortcuts"]["dictate_here"] = "Ctrl+Ctrl"
settings["audio"].update(dictation_insertion="paste", dictation_keep_copy=True)
print(json.dumps({"settings": settings}))' <<<"$settings")" >/dev/null
  fi
  kill "$server"
  wait "$server" 2>/dev/null || true
  server=""

  mkdir -p "$dest"
  if run export --help | grep -q -- '--transcript'; then
    # `--format steno` is accepted by every version; Khairan names the file `.khairan`.
    run export "$daily" --format steno --transcript --out "$work/export-$tag" >/dev/null
    exported=$(ls "$work/export-$tag"/*)
    mv "$exported" "$dest/daily.${exported##*.}"
  fi
  # One file, without the write-ahead log, its free pages dropped, under the version's own name.
  sqlite3 "$db" "VACUUM INTO '$dest/$(basename "$db")'"
  if [ -n "$(ls -A "$home/files" 2>/dev/null)" ]; then
    cp -R "$home/files" "$dest/files"
  fi
  if [ -f "$src/fixtures/device-sync.json" ]; then
    cp "$src/fixtures/device-sync.json" "$dest/device-sync.json"
  fi
  if [ -f "$src/fixtures/wrist/said.json" ]; then
    cp "$src/fixtures/wrist/said.json" "$dest/wrist.json"
  fi
  echo "$dest: schema $(sqlite3 "$dest/$(basename "$db")" 'PRAGMA user_version')" >&2
done
