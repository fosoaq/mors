# Mors

A utility client for [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition 26.3, with more
than 200 modules and its own launcher.

![The Mors launcher: the Play page with the installed version, play time and screenshots from the game](docs/images/launcher.png)

<sub>The picture shows a test account; the screenshots were taken in a local test world. Black hole: NASA's Goddard
Space Flight Center / J. Schnittman and B. Powell ([SVS 14576](https://svs.gsfc.nasa.gov/14576)).</sub>

Mors is not made by or affiliated with the Horizon project, Mojang or Microsoft. Many servers ban clients like this
one: use it only where it is allowed.

## Download

You only need the **launcher**. It downloads the client itself and keeps both up to date.

| Your computer | File on the [latest release](https://github.com/fosoaq/mors/releases/latest) |
| --- | --- |
| Mac with Apple silicon (M1 or newer), macOS 13 or newer | [`Mors-macOS-arm64.dmg`](https://github.com/fosoaq/mors/releases/latest/download/Mors-macOS-arm64.dmg) |
| Windows, 64-bit | [`Mors-Windows-x64.zip`](https://github.com/fosoaq/mors/releases/latest/download/Mors-Windows-x64.zip) |
| Linux, 64-bit, glibc 2.39 or newer (Ubuntu 24.04, Debian 13, Fedora 40) | [`Mors-Linux-x64.tar.gz`](https://github.com/fosoaq/mors/releases/latest/download/Mors-Linux-x64.tar.gz) |

There is no build for Intel Macs. The Windows and Linux launchers are new and have not been tried on real Windows or
Linux computers yet.

**Skip the other files** on the release (`mors-…`, `horizon-launcher-…`, `manifest-…`, `.sha256`): the launcher
downloads and checks what it needs by itself. "Source code" is added by GitHub and is not an app.

You also need a Microsoft account that owns Minecraft: Java Edition.

## Install on a Mac

1. Open `Mors-macOS-arm64.dmg`.
2. Drag **Mors** onto **Applications**.
3. Eject the Mors disk and open Mors from Applications.

### If macOS blocks the first start

Mors is not notarized by Apple, so the first time macOS says it could not verify the app. This happens once.

1. Close the message (do not move Mors to the Trash).
2. Open **System Settings → Privacy & Security** and scroll down to **Security**.
3. Next to the line about Mors, press **Open Anyway** and confirm.

On macOS 13 and 14 you can instead Control-click Mors, choose **Open**, then **Open** again.

If there is no **Open Anyway** button, this in Terminal removes the download mark from Mors. Run it only for a copy
you got from this repository:

```sh
xattr -dr com.apple.quarantine /Applications/Mors.app
```

## Install on Windows

Unpack the `.zip` into a folder of your own and run `mors-launcher.exe`. The program is not signed: if SmartScreen
stops it, press **More info → Run anyway**.

## Install on Linux

```sh
tar -xzf Mors-Linux-x64.tar.gz
./mors-launcher/mors-launcher
```

## First start

1. **GitHub token.** While this repository is private, the launcher asks for a token that can read it.
   - On the account that holds the repository:
     [a fine-grained token](https://github.com/settings/personal-access-tokens/new) for `fosoaq/mors` with
     **Contents: Read-only**.
   - An invited collaborator: GitHub's fine-grained tokens do not reach another person's repository, so make a
     [classic token](https://github.com/settings/tokens/new) with the `repo` scope. That scope covers every
     repository you can access, so give it an expiry date.

   On a Mac the token is kept in the keychain.
2. Press **Install**.
3. Press **Sign in with Microsoft**. The sign-in is done by Horizon's own signed launcher program.
4. Press **Play**. The first time, Minecraft's files are prepared (from an installed Minecraft 26.3, else downloaded
   from Mojang), so it takes longer.

In the game, **Right Shift** opens the menu with every module.

## Updates

The launcher checks for new versions while it is open. It installs a new Mors and updates itself; there is nothing
to download by hand again.

## For developers

### Layout

- `mod/`: the client, a native Horizon mod (`horizon-mod.toml`, the `mors` crate, mixin helpers).
- `launcher/`: the launcher. It installs Mors from this repository's releases and plays it through Horizon's own
  signed launcher program. Releases are signed with Mors' minisign key (`launcher/mors.pub`); `mors-release` packs
  and signs them.
- `horizon-patches/<pin>/`: the hooks Mors adds to Horizon, one patch each, as `git format-patch` files. They are
  the commits of the fork's branch `mors-hooks/<pin>` (repository `fosoaq/mors-horizon`) and are LGPL-3.0-or-later
  like Horizon.

### Building the client

Mors builds against a Horizon developer base made from the fork, never against a stock Nightly: the fork's hooks
exist only in a game built from it.

1. Build the fork's programs and its prebuilt SDK (`python3 tools/prebuilt_game.py build SDK` in the fork).
2. Install the base with `horizon-launcher developer-install` and prepare it.
3. `HORIZON_LAUNCHER_DEVELOPER_SDK=SDK horizon-launcher native-build <folder holding mod/> --version <developer tag>
   --trust-native-code`.

### The macOS installer

`mors-release package` and `add-launcher` build `Mors-macOS-arm64.dmg` along with the launcher's archive;
`mors-release dmg --launcher-app Mors.app --out DIR` builds it alone. It needs `dmgbuild`:

```sh
python3 -m venv dmg-venv
dmg-venv/bin/pip install -r launcher/packaging/macos/requirements.txt
export MORS_DMGBUILD="$PWD/dmg-venv/bin/dmgbuild"
```

The window's background is drawn by `launcher/packaging/macos/background.py` (needs Pillow).

### GitLab releases

The private mirror at `gitlab.com/fosoaq/mors` builds Linux and Windows in `.gitlab-ci.yml`. Build inputs and
release files live in its Generic Package Registry; the launcher reads them with either a GitLab personal token
(`read_api`) or a project deploy token (`read_package_registry`). Set the protected CI/CD variables
`MORS_SIGN_KEY_B64` (base64 of `~/.config/mors/minisign.key`) and `MORS_SIGN_PASSWORD`, and protect `mors-v*` tags.
The `mors` project must allow its CI job token to read the private `baritone-mors` submodule; the allowlist is now
configured for that access.

For a release, build the macOS package with `mors-release package` and upload its unsigned files first:
`bash ci/upload-macos.sh VERSION PACKAGE_DIR`. Then push the matching `mors-vVERSION` tag; GitLab builds the other
platforms, signs all manifests, verifies the release, and publishes the launcher feed. To publish an optional mod,
run `mors-release publish-mod` to update/sign `mods/index.json`, upload its `.hmod` with
`bash ci/publish-mod-package.sh ID FILE.hmod`, then run `bash ci/sync-index.sh` so the launcher can see the new signed feed.

### Commits

English, lowercase conventional prefixes with the area as scope: `feat(aura): ...`, `fix(esp): ...`, `perf:`,
`refactor:`, `docs:`, `build:`, `chore:`. The subject says what changed for the player.

## Licence

Mors is GPL-3.0-or-later (`LICENSE`). The Horizon patches are LGPL-3.0-or-later, as Horizon is. Code ported from
other clients names its source and licence where it is used.
