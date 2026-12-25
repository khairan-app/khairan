---
name: migration
description: Change Sténo's SQLite schema or a setting (new field, new default value, rename) without breaking existing installs. Use for "add a column", "new setting", "change the default".
---

# SQLite schema and settings

Users update in place, from the prebuilt package (`scripts/install.sh`, the `.deb`, or the
app's automatic update) or from source (`make install` on their clone): the migrations run at
the next start, on macOS and Linux alike. Their database and their settings must keep working,
with no data loss. The database is `khairan.db` in the data folder
(`crates/khairan-core/src/paths.rs`): `~/Library/Application Support/Khairan/` on macOS,
`~/.local/share/Khairan/` on Linux (`$XDG_DATA_HOME/Khairan/` when that variable is set).

## SQLite schema

1. Create `crates/khairan-core/src/db/migrations/NNN_topic.sql` (next number, 3 digits).
   **Never edit a migration that has been merged into `main`.**
2. Append it to the `include_str!` list in `crates/khairan-core/src/db/mod.rs`.
3. Prefer additive migrations (`ALTER TABLE … ADD COLUMN … DEFAULT …`). Think about indexes
   and the FTS5 table if a text column must be searchable.
4. Update the queries (`db/<domain>.rs`: `meetings.rs`, `segments.rs`, `requests.rs`…), the types,
   and `docs/contracts.md` §1.
5. A new column or table of a note, a folder, a project or a meeting either goes to the user's other
   devices or stays on this one (`docs/contracts.md` §10, « What never leaves »). Decide which, and say
   it in the lists of `db/device_sync/tracking_tests.rs` or `meeting_reading_tests.rs`: their tests
   `everything_there_is_of_…` fail until then. If it goes there, it takes a path of its own in the
   tables of `inbound/device_sync.rs`, `FORMAT_LEVEL` goes up, and `fixtures/device-sync.json` is
   written again: the user's other devices may stay at an older version (`docs/contracts.md` §10,
   « Between versions »).
6. Test: a test that opens a database, applies every migration and checks the new column;
   plus the perf test if search is affected
   (`cargo test -p khairan-core --release --test perf -- --ignored --test-threads=1`).
   Then `cargo test -p khairan-cli --test data_folders`: it opens the data folders written by
   released versions (`fixtures/data-folders/`) and checks the migrated schema equals a new
   install's and the user's data and settings still read back.

## Settings

Typed settings live in `crates/khairan-core/src/settings/` (`mod.rs` and one file per section) and
are described in
`docs/contracts.md` §4.

- **New setting**: default via `serde(default)` so older files still load; add it to the UI
  (`app/ui/src/routes/settings/`) with its translation.
- **Changed default**: already-saved settings keep the old value (real case: the wake word
  stayed "Scribe" after the rename). If the old value must change, write an explicit upgrade
  step and test it.
- **Rename or format change**: keep reading the old format (see the "ancien format encore lu"
  test in `settings/tests.rs`).
- Team settings (TOML import/export): never let personal data in
  (test `cli::reglages_d_equipe_sans_donnees_perso`).
