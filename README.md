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

All 47 fighters in every costume and form and 16 arenas. **1P VS COM**, **1P VS 2P**, **COM VS COM**, **Team Battle**
(two against two) and **Free for All** (four, each alone) with the computer in the empty places, **Practice** and a
**Motion Gallery**. In the four-player modes others join by pressing a button in the select screen.

A fight is one round of 99 seconds with three bars of health.

| Action | Buttons |
| --- | --- |
| Punch, kick, guard, energy | P, K, G, E: square, triangle, cross, circle, or U, I, J, K |
| A series | the next button while the last one still goes on |
| Dash, back dash, sidestep | twice ahead, twice back, up or down |
| Gather ki | hold G and tap back twice, holding the second |
| Death move | ahead or back with E, for 2 bars of ki; some end a series |
| Teleport behind | tap ahead in the guard as the blow lands, for 1 bar |
| After one sent flying | E |
| Throw | P + G |
| Transform | P + K + G, with ki enough for the form |
| Hyper mode, and in it the ultimate | P + K + G + E |
| Pause, with the whole skill list | Start or Enter |

On a touch screen the pairs have buttons of their own.

## What the alpha covers

From the disc: every fighter's commands and series, the time of each strike and of what may follow it, its reach by the
limb's own way, damage and effect by what the other is doing (standing, attacking, in the air, from behind, guarding),
what each costs in ki, steps, the sounds and voices of the moves, the forms, and the screens' pictures and letters.

This pak's own, for the disc's program has them and its data does not:

- How long the reactions hold, how damage shrinks in a long series, how fast ki comes and goes.
- The looks of energy: blasts, beams and auras are drawn from the disc's pictures, but alike for all but their colour.
- The ultimate attack is a rush of the fighter's own strikes, not the film of the original.
- The sounds of blows and guards, picked by their shape, and the arenas' songs.
- The computer's play, the camera, and the modes for four.
- The arena is a circle of 9 m on the disc's flat floor.

Missing: Dragon Universe and the tournament, capsules, the button duels, fused and absorbed forms gained in a fight,
breakable scenery, moving faces, movies, settings, saves and online play.

## Development

- `src/` is the builder, as a command line and as OpenKumite's module.
  `moves.rs` reads the disc's commands, moves and hits, `pictures.rs` the screens, `voices.rs` the sound banks.
- `game/src/`: `model.rs` reads the GLBs, `moves.rs` a fighter's commands and moves, `fight.rs` has the rules, `cpu.rs`
  the computer's pad, `view.rs` the camera and the energy, `ui.rs` the screens.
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
