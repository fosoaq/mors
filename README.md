# Mors

A utility client for [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition 26.3.

Mors is not made by or affiliated with the Horizon project or Mojang. Many servers ban clients like this one: use it
only where it is allowed.

## Layout

- `mod/`: the client, a native Horizon mod (`horizon-mod.toml`, the `mors` crate, mixin helpers).
- `horizon-patches/<pin>/`: the hooks Mors adds to Horizon, one patch each, as `git format-patch` files. They are
  the commits of the fork's branch `mors-hooks/<pin>` (repository `fosoaq/mors-horizon`) and are LGPL-3.0-or-later
  like Horizon.

## The launcher

`launcher/` is the Mors launcher: it installs Mors from this repository's releases and plays it through Horizon's own
signed launcher program, which signs in with Microsoft and starts the game. While the repository is private it asks for
a GitHub token that can read it (fine-grained, Contents: read-only), kept in the macOS keychain. Releases are signed
with Mors' minisign key (`launcher/mors.pub`); `mors-release` packs and signs them.

## Building

Mors builds against a Horizon developer base made from the fork, never against a stock Nightly: the fork's hooks
exist only in a game built from it.

1. Build the fork's programs and its prebuilt SDK (`python3 tools/prebuilt_game.py build SDK` in the fork).
2. Install the base with `horizon-launcher developer-install` and prepare it.
3. `HORIZON_LAUNCHER_DEVELOPER_SDK=SDK horizon-launcher native-build <folder holding mod/> --version <developer tag>
   --trust-native-code`.

## Commits

English, lowercase conventional prefixes with the area as scope: `feat(aura): ...`, `fix(esp): ...`, `perf:`,
`refactor:`, `docs:`, `build:`, `chore:`. The subject says what changed for the player.

## Licence

Mors is GPL-3.0-or-later (`LICENSE`). The Horizon patches are LGPL-3.0-or-later, as Horizon is. Code ported from
other clients names its source and licence where it is used.
