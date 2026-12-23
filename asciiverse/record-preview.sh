#!/bin/sh
# Records asciiverse/another-rift.cast, the catalog preview (100x30), with
# hub's castrec (../../hub): the first 58 seconds of the intro in Mosaic.
# Run from the repo after cargo build --release, with the game in data/.
set -eu
hub=${HUB:-../../hub}
home=$(mktemp -d)
CAST_COLS=100 CAST_ROWS=30 HOME="$home" XDG_DATA_HOME="$home/data" \
  python3 "$hub/tools/castrec.py" asciiverse/another-rift.cast . "w60" -- target/release/another-rift --seconds 58 --sound off
rm -rf "$home"
