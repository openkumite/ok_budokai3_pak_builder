# Dragon Ball Z: Budokai 3 for OpenKumite (alpha)

Play **Dragon Ball Z: Budokai 3** in [OpenKumite](https://github.com/openkumite/openkumite) with your own disc
(PlayStation 2, Europe, SLES-52730). This is a pak builder: a plugin that OpenKumite downloads apart from the engine. It
makes the game's pak on your device and contains no game data. Keep the pak for your own use.

The [converter](https://github.com/openkumite/ok_budokai3_converter) supplies the models, motions, pictures and sound.
The game runs as a Rust WebAssembly module inside OpenKumite, without a BIOS or an emulator.

## Build and play

In OpenKumite open **Game data → Pak builders** and get Budokai 3, or add `budokai3.builder` from the
[releases](https://github.com/openkumite/ok_budokai3_pak_builder/releases) as a file. Then choose your disc: a CHD or
ISO, or a ZIP or 7z of one. The pak is about 1.06 GB, or 740 MB without the music, and takes a minute or two to make.

From source, with stable Rust and `sh`:

```sh
rustup target add wasm32-wasip1
mkdir -p out
cargo run --locked --release -- budokai3 out/budokai3.pak --budokai3 "/path/to/Dragon Ball Z - Budokai 3.iso"
openkumite out/budokai3.pak
```

Add `--without budokai3/music` to leave the music out.

## The game

All 47 fighters in every costume and form and 16 arenas, in five modes: **VS CPU**, **VS PLAYER** on one computer,
**PRACTICE** (the other fighter stands still and recovers), **WATCH** (the computer against itself) and **MOTION GALLERY**.
A match is the first to two rounds of 60 seconds.

| Action | Solo keyboard | Pad |
| --- | --- | --- |
| Left punch, right punch | U, I | 1, 2 |
| Left kick, right kick | J, K | 3, 4 |
| Another strike | Forward or Down with a button | the same |
| Energy blast | U + I | 1 + 2 |
| Guard high and middle | hold Back | the same |
| Guard middle and low | hold Down + Back | the same |
| Sidestep | Up, Down | the same |
| Pause, with this list | Enter | Start |

Forward is towards the opponent, and from afar it is a dash. When a strike lands or is guarded, press the next one: up
to three, and the third hit knocks down. A blast is guarded high or stepped around.

## What the alpha covers

Every motion is the disc's: strikes, guards, reactions, falls and power-up poses. The original move lists, damage and
computer play are not decoded, so the rules are this pak's own:

- A strike's button, height, reach and moment of contact are measured on its motion. Damage follows from its speed.
- Each fighter has up to twelve strikes, not the whole move list. Some have one strike on two buttons.
- The energy blast is this pak's: a plain ball of light with the right punch's motion, the same for everyone.
- Which sound goes with what is a guess from the sounds' shape, as are the arenas' songs.
- The arena is a circle of 7 m on the disc's flat floor. There are no walls.

Missing: ki, transformations in a fight, special attacks and beams, flying and air fights, teleports, throws, Dragon
Universe and the tournament, capsules, breakable scenery, voices, faces, movies, settings, saves and online play.

## Development

- `src/` is the builder, as a command line and as OpenKumite's module.
- `game/src/`: `model.rs` reads the GLBs, `moves.rs` finds and measures a fighter's motions, `fight.rs` has the rules,
  `cpu.rs` the computer's pad, `view.rs` the camera, `ui.rs` the screens.
- `sh check.sh` runs formatting, Clippy and the tests. These variables add a build with and without music, every fighter,
  costume and clip, a match in every arena, and pictures from the engine:

```sh
BUDOKAI3_DISC="/path/to/Dragon Ball Z - Budokai 3.iso" OK_BUDOKAI3_PAK="$PWD/out/budokai3.pak" \
OPENKUMITE="/path/to/openkumite" sh check.sh
```

- `CARGO_ARGS=--locked sh ../ok_pak_common/build_module.sh . out` makes `out/budokai3.builder`, with
  [ok_pak_common](https://github.com/openkumite/ok_pak_common) beside this folder. A tag `vX.Y.Z` releases it.

[MIT](LICENSE). Based on the [Garouden builder](https://github.com/openkumite/ok_garouden_pak_builder). Unofficial, not
affiliated with the makers or publishers of Dragon Ball Z: Budokai 3. It belongs to its owners.
