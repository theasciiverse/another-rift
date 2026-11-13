# Another Rift

Eric Chahi's *Another World* (1991), drawn in Braille in your terminal.

Another Rift is a new engine for the game. It runs the game's own bytecode
and polygons and draws every frame with Braille characters, two colours a
cell. It plays your own copy of the game: point it at the `game` folder of
the 20th Anniversary Edition (sold on GOG and Steam).

## Playing

```
another-rift --data /path/to/Another\ World/game
```

The data is also found in `$ANOTHER_RIFT_DATA`, `./data`, or
`~/.local/share/another-rift`.

| Key | |
|---|---|
| Arrows or WASD | move, jump, crouch |
| Space or Enter | the button: kick, shoot, charge |
| P | pause |
| Q or Esc | quit |

Terminals with the kitty keyboard protocol (kitty, WezTerm, foot, Ghostty)
report key releases, so held keys are exact. Elsewhere a key counts as held
while its repeats keep coming.

Options: `--part 16001..16009` starts at a part of the game,
`--difficulty 0|1|2`, `--lang en|fr|de|es|it`.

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

## Licence

The engine is GPL-3.0-or-later; see `LICENSE`.
