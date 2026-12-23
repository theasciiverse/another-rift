# Another Rift

Eric Chahi's *Another World* (1991) in your terminal.

**You need your own copy of the game to play:** *Another World: 20th
Anniversary Edition*, sold on
[GOG](https://www.gog.com/en/game/another_world_20th_anniversary_edition) and
[Steam](https://store.steampowered.com/app/233550/). Another Rift is a new
engine for it and does not include the game.

It runs the game's own bytecode and polygons and draws every frame in
Mosaic (blocks, sextants and diagonal wedges) or in Braille, with the
game's sound and music.

## Playing

```
another-rift
```

A copy installed by GOG or Steam is found by itself in their usual places.
If none is found, the first screen asks for it: give it GOG's Linux
installer (the `.sh`) or the game's folder, by typing or pasting the path or
dropping the file on the window. GOG's Windows installer (`.exe`) works too
where [innoextract](https://constexpr.org/innoextract/) is installed.

The same from the command line:

```
another-rift --install gog_another_world_20th_anniversary_edition_2.0.0.2.sh
another-rift --data /path/to/Another\ World/game
```

`$ANOTHER_RIFT_DATA` and `./data` are looked in as well. Unpacked games go
to `~/.local/share/another-rift` (`%APPDATA%\another-rift` on Windows).

| Key | |
|---|---|
| Arrows or WASD | move, jump, crouch |
| Space or Enter | the button: kick, shoot, charge |
| V | switch between Mosaic and Braille |
| P | pause |
| Q or Esc | quit |

Terminals with the kitty keyboard protocol (kitty, WezTerm, foot, Ghostty)
report key releases, so held keys are exact. Elsewhere a key counts as held
while its repeats keep coming.

Options: `--part 16001..16009` starts at a part of the game,
`--difficulty 0|1|2`, `--lang en|fr|de|es|it`,
`--picture mosaic|braille`, `--sound remastered|original|off`.

## Building

```
cargo build --release
```

## Credits

*Another World* was designed, programmed and drawn by Eric Chahi, with
music and sound by Jean-François Freitas. The game's data stays his.

The engine was written with Chahi's own Technical Book (his handwritten
notes on the virtual machine, included with the 20th Anniversary Edition)
and with two engines by others as references: Gregory Montoir's rawgl and
Fabien Sanglard's Another World bytecode interpreter.

## License

The engine is GPL-3.0-or-later; see `LICENSE`.
