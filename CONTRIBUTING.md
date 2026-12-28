# Contributing to Mors

Thanks for wanting to help. Bug reports and ideas are as welcome as code.

## Reporting a bug

Open an [issue](https://github.com/fosoaq/mors/issues/new/choose) with the bug form. What helps most:

- the Mors version (the launcher shows it on Play, the game on the title screen) and your system;
- what you did, what you expected, what happened instead;
- the module and its settings, and whether it happened in single player or on a server (which one, if you can say);
- the game's log for a crash: the launcher's **Play → Log**, or **Settings → About → Launcher logs**.

A security problem (for example a way for a server to read your files or your account) does not go in a public
issue: see [`SECURITY.md`](SECURITY.md).

## Ideas

Open an issue with the idea form. Say what the module or change does for the player and where it matters (a kind of
server, a game mode). A link to how another client does it is fine in the issue; see "Licences" for code.

## Pull requests

1. Open an issue first for anything larger than a small fix, so the work isn't wasted.
2. Keep a pull request to one change. Match the code around it: the `mors-core` crate (`mod/src/core/`) holds
   everything that can run without the game and is tested on its own; the game side (`mod/src/game/`, `mod/src/mixins/`)
   stays thin.
3. Format and test. CI refuses code that `rustfmt` would change (`rustfmt.toml` holds the settings):

   ```sh
   cargo fmt --manifest-path launcher/Cargo.toml                      # the launcher
   git ls-files 'mod/*.rs' | xargs rustfmt --edition 2024             # the client (its crate needs the game to build)
   cargo test --manifest-path mod/src/core/Cargo.toml                 # the client's core
   cargo test --manifest-path launcher/Cargo.toml                     # the launcher
   ```

   A change to how a module plays should also be tried in the game: building the client needs the Horizon fork's
   developer base (README, "Building the client").
4. Write everything in English; only the Russian translations (`ru_ru`, `launcher/lang/ru.json`, `mod/assets/mors/lang/ru_ru.json`) are Russian.

### Commit messages and the changelog

Lowercase conventional prefixes with the area as scope: `feat(kill_aura): ...`, `fix(esp): ...`, `perf:`,
`refactor:`, `docs:`, `build:`, `ci:`, `chore:`. The subject says what changed for the player, not which function.
A pull request is squashed into one commit whose subject is the PR's title, in the same form.

A change players notice adds a line under `## Unreleased` in `CHANGELOG.md` (the launcher: `launcher/CHANGES.md`):
English, written for players, the module's name in bold at the start. Releases are made from these lines.

### Licences

Mors is GPL-3.0-or-later, and so is what you contribute.

- Code may be ported from GPL-3.0 projects. Then the file says so in one line and `CREDITS.md` gets a row with the
  project, its copyright holder and its licence.
- Never copy code from sources whose licence does not allow it in a GPL project: PolyForm and other non-commercial or
  "source available" licences, closed clients, or decompiled game code. Ideas and behaviour are fine; their code is not.
- The Horizon patches in `horizon-patches/` are LGPL-3.0-or-later, as Horizon is.
- A new library in the launcher means running `cargo about generate about.hbs -o THIRD-PARTY-LICENSES.md` in
  `launcher/`.

## Using Mors

Many servers forbid clients like this one. Use it where it is allowed; pull requests whose only purpose is to harm
servers or other players' accounts (password guessing, crash exploits against servers) are not taken.
