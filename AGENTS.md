# AGENTS.md

## Project overview

`obm` — a Rust CLI tool (`clap`) for exporting osu!lazer beatmap collections from a local `client.realm` database to CSV, and importing them back by downloading `.osz` files and sending them to osu!lazer.

## Build, test & run

```bash
nix-shell --run "cargo test"
nix-shell --run "cargo build --release"
nix-shell --run "cargo run -- export"             # export collections
nix-shell --run "cargo run -- import file.csv"    # import from CSV
```

A Nix dev shell is provided in `shell.nix`. It builds and caches `realm-core` v14.14.0 (with `REALM_ENABLE_SYNC=OFF` and `REALM_ENABLE_ENCRYPTION=OFF`) and exports `REALM_CORE_DIR` and `LIBCLANG_PATH` for `crates/realm-sys`.

## Workspace layout

- `Cargo.toml` — Workspace root + `obm` binary crate (`src/main.rs`, `src/models.rs`, `src/realm_reader.rs`, `src/exporter.rs`, `src/importer.rs`).
- `crates/realm-sys/` — Thin `bindgen` FFI crate linking statically against `realm-core`'s C API (`librealm-ffi-static.a`, `librealm-object-store.a`, `librealm-parser.a`, `librealm.a`).

## Key architectural notes

- **Dynamic read-only Realm access (`src/realm_reader.rs`)**: Opens `client.realm` with `RLM_SCHEMA_MODE_IMMUTABLE` and a no-op scheduler (`realm_scheduler_new`), looking up classes and properties dynamically by name. No hardcoded schema version is needed.
- **Download mirror**: Hardcoded to `catboy.best` (`/d/{setId}`). The `DownloadLink` field in the CSV uses this mirror.
- **osu! binary detection**: The `import` command searches `PATH` (via `which`) for executables named `osu!`, `osu-lazer`, or `osu-lazer-bin`.

## Gitignored outputs

`collections.csv` and `test.csv` are gitignored — they are program output, not source.
