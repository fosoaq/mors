# Credits

Mors is GPL-3.0-or-later (`LICENSE`). This file lists what it takes from other projects, with their licences.

## Code ported from other projects

These parts were translated into Rust from GPL code. The source files carry a short note that points here.

| In Mors | Taken from | Licence |
| --- | --- | --- |
| `mod/src/core/src/modules/anticheat_detect.rs`: the detection table (ping and keep-alive id patterns, plugin channels, how certain each is) and its guess | [LiquidBounce](https://github.com/CCBlueX/LiquidBounce), © 2015–2026 CCBlueX: `ModuleAntiCheatDetect` | GPL-3.0-or-later |
| `mod/src/core/src/modules/anti_vanish.rs`: the sensors (the Tab-completion probe, suspicious sounds, invisible players nearby) | [Autism Client](https://github.com/AutismDevelopment/Autism-Client), © Melonik: AntiVanish | GPL-3.0 |
| `mod/src/core/src/modules/plugin_scan.rs`: the active probe (asking the server to complete `/version`, `/plugins`, `/help` and each letter) | [Autism Client](https://github.com/AutismDevelopment/Autism-Client), © Melonik: the plugin scanner | GPL-3.0 |

## Written after other GPL clients

These modules were written anew in Rust, closely following how the same feature works in a GPL client (its
behaviour, settings, modes and default lists). They are named here in case any of that counts as taken from it.

| In Mors (`mod/src/core/src/`) | Modelled on | Licence |
| --- | --- | --- |
| `gui.rs` (the click GUI's behaviour), `modules/combine_mobs.rs`, `derp.rs`, `silent_hotbar.rs`, `tp_aura.rs`, the default list in `xray.rs` | [LiquidBounce](https://github.com/CCBlueX/LiquidBounce), © 2015–2026 CCBlueX | GPL-3.0-or-later |
| `modules/criticals.rs`, `discord_presence.rs`, `highway_builder.rs`, `notebot.rs` (also its text song format), `waypoints.rs`, the default blacklist in `auto_eat.rs` | [Meteor Client](https://github.com/MeteorDevelopment/meteor-client), © Meteor Development | GPL-3.0 |
| `modules/fake_player.rs`, `block_esp.rs`, `storage_esp.rs` (its default list from Autism Client) | Meteor Client, LiquidBounce and [Autism Client](https://github.com/AutismDevelopment/Autism-Client) | GPL-3.0 |

## Horizon

- `horizon-patches/`: hooks added to [Horizon](https://github.com/horizon-rust/horizon). They are the commits of
  the fork [`fosoaq/mors-horizon`](https://github.com/fosoaq/mors-horizon), LGPL-3.0-or-later like Horizon.
- `launcher/vendor/`: two of Horizon's crates, copied unchanged (LGPL-3.0-or-later; see `launcher/vendor/README.md`).
- Releases carry the game built from that fork and Horizon's own launcher program, unchanged. Their source: the fork
  above and Horizon's repository ([mirror](https://github.com/rdbtCVS/horizon)).

## Bundled mods

- `mods/baritone`: [Baritone for Horizon](https://github.com/fosoaq/baritone-mors), a fork of
  [baritone-rs](https://github.com/awake-devel/baritone-rs), itself a port of
  [Baritone](https://github.com/cabaletta/baritone) (LGPL-3.0). See its own `CREDITS.md`.

## Rust crates

The launcher's crates and their licences are in `launcher/THIRD-PARTY-LICENSES.md`, also built into the program
(Settings → About → Third-party licences).

## Fonts, icons and pictures

- [Onest](https://github.com/simpals/onest) and [Unbounded](https://github.com/googlefonts/unbounded): SIL Open Font
  License 1.1 (`launcher/assets/fonts/OFL-*.txt`).
- [Lucide](https://lucide.dev) icons: ISC (`launcher/assets/icons/LICENSE-lucide.txt`).
- The black hole on the title screen and in the launcher: NASA's Goddard Space Flight Center / J. Schnittman and
  B. Powell ([SVS 14576](https://svs.gsfc.nasa.gov/14576)). Details for the game's files are in `mod/NOTICE.md`.
