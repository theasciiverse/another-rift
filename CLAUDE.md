# Another Rift

Asciiverse engine for Eric Chahi's Another World (1991), drawn in Mosaic
(or Braille, V switches).
Rust + Ratatui. It runs the game's own bytecode and polygons, read from the
player's copy of the 20th Anniversary Edition (GOG or Steam), the way
ScummVM runs the games it supports. We ship our engine, never the game's data.

**Status (2026-12-23):** 0.2.0, for the catalog: with no copy of the game
found, the first screen (`src/setup.rs`) says the player needs their own and
takes GOG's installer or the game folder there. First cut 2026-11-13. The intro plays from
start to end, the game carries on into the first level, and it takes input
(Lester swims out of the pool and walks on). Text is drawn. Sound and
music since 2026-12-14 (`src/sound.rs`).
The 100x30 preview is `asciiverse/another-rift.cast` (58 s of the intro in
Mosaic, `asciiverse/record-preview.sh`).

## Name

Another World becomes Another Rift: the game's inciting event is a physics
experiment that tears Lester Knight Chaykin into another dimension, a
literal rift between worlds.

## Source situation (checked 2026-11-13)

- The open engines are reverse-engineered: Gregory Montoir's raw/rawgl,
  and Fabien Sanglard's bytecode interpreter (GPL-2.0-or-later). rawgl's
  current repository has no license file.
- The game's data is Chahi's and still sold (20th Anniversary Edition).
  Every open engine asks for the player's own data files.
- So Another Rift is our own engine (GPL-3.0-or-later, compatible with the
  references), and players point it at their own copy.

## The game files

`cargo run --release -- --install FILE` unpacks GOG's Linux installer for
development; `data/` in this folder works too, and `.gitignore` keeps it and
the installers out of git. The primary reference for the VM is Chahi's
Technical Book, which comes with GOG's extras: 63 handwritten pages in
French with one page per VM instruction, the memory layout, the polygon
format with a worked example, pages, palettes and variables.

## Data layout (20th Anniversary Edition, `data/game/`)

- `DAT/FILEnnn.DAT`: the original resources, uncompressed, numbered as in
  the 1991 memory list. Per part: palette, bytecode, polygons, plus the
  shared polygon bank FILE017 (0x11). Intro is 23/24/25. The `*2011.*`
  files are the remaster's own and unused.
- `BGZ/filennn.bgz`: gzip'd 320x200 8-bit BMPs, the few screens the
  original drew as bitmaps. `BGZ/Font_small.bgz`: the 8x8 font, a 16x16
  grid of glyphs by character code (starting at code 0, not the space).
- `TXT/Linux/<LANG>.txt`: strings, one per line, Latin-1, `\n` written
  out; line i is string id `IDS[i]` in `src/text.rs`.
- `WGZ/fileNNN.wgz`: gzip'd WAVs by sound resource number, the
  remastered sounds (some long 44.1 kHz stereo recordings with extra
  chunks before `data`; `B` endings and `-EX-`/`-IN-`/`-GR-` variants);
  `WGZ/original/`: the 1991 samples (8-bit mono, 9943 Hz).
- `OGG/`: music. `Intro_20th.ogg` and the ambient `amb5001` to `amb5011`
  (remastered); `original/intro.ogg` and `original/ending.ogg`.

## Code

- `src/resource.rs`: finds the data, loads parts and bitmaps
- `src/vm.rs`: the bytecode machine (256 variables, 64 tasks, 27 opcodes)
- `src/video.rs`: four 320x200 pages, palettes, the polygon filler, text
- `src/text.rs`: strings and font
- `src/render.rs`: the page into cells, 4:3. Mosaic (default, 2026-12-14):
  4x6 samples a cell, majority colour per sample, matched by
  `src/mosaic.rs` (shared with Terminal Orbit) against blocks, thin bars,
  quadrants, sextants and the diagonal wedges of Symbols for Legacy
  Computing, two colours, rows over threads (2.8 ms at 186x70). A wedge
  must clearly beat the best plain shape (`SLANT_KEEP`), else the game's
  dithering turns into zigzags. Braille: majority colour per dot, the two
  commonest colours as background and raised dots. `--picture` picks one,
  V switches while playing; `--dump --cells` draws the chosen picture as a terminal shows it (Mosaic by its geometry, `mosaic::covers`)
- `src/install.rs`: finding the player's copy (own folder, then GOG and
  Steam install places, Steam's other libraries from libraryfolders.vdf,
  folders named Another World, four levels down) and `--install FILE`:
  GOG's Linux .sh unpacked with the zip crate (78 MB, a few
  seconds), the Windows .exe through
  innoextract when on the PATH. The Steam search is untested. `--part N --pos C` starts at a checkpoint (variable 0)
- `src/setup.rs`: the first screen when `find_data` finds nothing and
  stdout is a terminal. A folder given there is remembered in
  `game-folder.txt` in our data folder; an installer is unpacked beside and
  moved in whole. `av` starts titles in their install folder with stderr in
  a log, so an error message alone would never be seen
- `src/sound.rs`: the bytecode's sound cues (opcode 0x18 a sample on one
  of four channels with a pitch index and volume, 0x1A music, resource 0
  stop all) mixed to 44.1 kHz stereo and played through rodio. Pitch from
  the Amiga period table (the edition starts one lower and skips 170),
  the edition's file names, loops and variants as rawgl documents them.
  `--sound remastered` (default, as the edition), `original`, `off`; the
  VM sets variable 0xDE to match at each part start, as the edition does,
  and the remastered scripts then ask for other sounds and the ambient
  music (5000 stops it). Music numbers with no file in the edition
  (4000, 4001, 4025) play nothing, as in rawgl. P pauses the sound too.
  `--dump DIR --wav FILE` renders the sound in step with the frames:
  `asciiverse/another-rift-intro-sound.mp4` (the intro in Mosaic at
  128x40 with its sound, 102 s) was made that way with ffmpeg concat
- `src/input.rs`: held keys (kitty protocol exact, else press and repeat)
- `src/main.rs`: terminal front end, plus `--dump DIR` (frames as PPM,
  `--cells 100x30` for the Braille view) for checking without a terminal

Useful:

```bash
cargo run --release                                  # play (data/ found automatically)
cargo run --release -- --part 16002                  # start at the first level
cargo run --release -- --dump out/intro --frames 1600   # frames as images
RUST_LOG=debug cargo run --release 2>play.log        # session log: keys, state every 25 frames
```

Recording the preview: `asciiverse/record-preview.sh`.

## Next

- Sound: listen through the whole game; the volume balance between music
  (`MUSIC_GAIN`) and effects is set by measurement only so far
- Text at small sizes: at 100x30 eight game pixels share two cells, so
  text turns to dots; draw it as real terminal characters over the picture
- Thin lines (the synchrotron ring) drop out under majority sampling in
  Braille; Mosaic draws the ring whole
- Gamepad, pause screen, save points (the game's own checkpoint codes)
- Check the full game plays through
