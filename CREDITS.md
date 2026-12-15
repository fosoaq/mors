# Credits

Mors is GPL-3.0-or-later (`LICENSE`). This file lists what it takes from other projects, with their licences.

## Code ported from other projects

These parts were translated into Rust from GPL code. The source files carry a short note that points here.

| In Mors | Taken from | Licence |
| --- | --- | --- |
| `mod/src/core/src/modules/anticheat_detect.rs`: the detection table (ping and keep-alive id patterns, plugin channels, how certain each is) and its guess | [LiquidBounce](https://github.com/CCBlueX/LiquidBounce), CCBlueX: `ModuleAntiCheatDetect` | GPL-3.0-or-later |
| `mod/src/core/src/modules/anti_vanish.rs`: the sensors (the Tab-completion probe, suspicious sounds, invisible players nearby) | [Autism Client](https://github.com/AutismDevelopment/Autism-Client): AntiVanish | GPL-3.0 |
| `mod/src/core/src/modules/plugin_scan.rs`: the active probe (asking the server to complete `/version`, `/plugins`, `/help` and each letter) | [Autism Client](https://github.com/AutismDevelopment/Autism-Client): the plugin scanner | GPL-3.0 |

## Horizon

- `horizon-patches/`: hooks added to [Horizon](https://github.com/horizon-rust/horizon). They are the commits of
  the fork [`fosoaq/mors-horizon`](https://github.com/fosoaq/mors-horizon), LGPL-3.0-or-later like Horizon.
- `launcher/vendor/`: two of Horizon's crates, copied unchanged (LGPL-3.0-or-later; see `launcher/vendor/README.md`).

## Bundled mods

- `mods/baritone`: [Baritone for Horizon](https://github.com/fosoaq/baritone-mors), a fork of
  [baritone-rs](https://github.com/awake-devel/baritone-rs), itself a port of
  [Baritone](https://github.com/cabaletta/baritone) (LGPL-3.0). See its own `CREDITS.md`.

## Fonts, icons and pictures

- [Onest](https://github.com/simpals/onest) and [Unbounded](https://github.com/googlefonts/unbounded): SIL Open Font
  License 1.1 (`launcher/assets/fonts/OFL-*.txt`).
- [Lucide](https://lucide.dev) icons: ISC (`launcher/assets/icons/LICENSE-lucide.txt`).
- The black hole on the title screen and in the launcher: NASA's Goddard Space Flight Center / J. Schnittman and
  B. Powell ([SVS 14576](https://svs.gsfc.nasa.gov/14576)). Details for the game's files are in `mod/NOTICE.md`.
