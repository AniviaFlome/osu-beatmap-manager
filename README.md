# Osu Beatmap Manager

Import and export your osu!lazer beatmaps.

## What it does
- **Exporting**: Reads your local `client.realm` database (via `realm-core`'s C API) and creates a CSV file containing beatmaps and collections.
- **Importing**: Downloads `.osz` files from beatmap mirrors and sends them directly to osu!lazer.

## Installation
1. Clone the repository:
    ```bash
    git clone https://github.com/aniviaflome/osu-beatmap-manager.git
    cd osu-beatmap-manager
    ```
2. Build the project inside the Nix dev shell (which builds and caches `realm-core` automatically):
    ```bash
    nix-shell --run "cargo build --release"
    ```
   The compiled binary is at `target/release/obm`.

   *(Outside Nix, set `REALM_CORE_DIR` to a prefix containing `include/realm.h` + static `realm-core` libs, or `REALM_CORE_SRC_DIR` to a `realm-core` source tree with submodules.)*

## Usage

### Exporting your Collections
```bash
# Uses default ~/.local/share/osu/ path and writes collections.csv
./target/release/obm export

# Or via Cargo inside nix-shell:
nix-shell --run "cargo run -- export"
```

You can optionally specify a custom output CSV and osu! database directory:
```bash
./target/release/obm export output_collections.csv --osu-dir /path/to/my/osu/
```
The resulting CSV provides metadata like Artist, Title, Difficulty, StarRating, BPM, CS/AR/OD/HP, Length, Ruleset, Status, Beatmap/Set IDs, MD5, and mirror download/preview links.

### Importing `.osz` from a CSV
```bash
# Parses the CSV and sends downloads directly to osu!lazer
./target/release/obm import collections.csv
```
