## Download

You only need the **launcher**. It downloads the client itself and keeps both up to date.

| Your computer | File |
| --- | --- |
| Mac with Apple silicon (M1 or newer), macOS 13 or newer | [**`Mors-macOS-arm64.dmg`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.2/Mors-macOS-arm64.dmg) |
| Windows, 64-bit | [**`Mors-Windows-x64.zip`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.2/Mors-Windows-x64.zip) |
| Linux, 64-bit, glibc 2.39 or newer | [**`Mors-Linux-x64.tar.gz`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.2/Mors-Linux-x64.tar.gz) |

There is no build for Intel Macs. The other files on this release are used by the launcher; “Source code” is added by GitHub and is not an app.

## What's new in 0.19.2

### Sign in with a token

- Add a Minecraft access token or Microsoft refresh token directly, with automatic type detection and no App ID prompt.
- Import a Microsoft cookie `.txt` export by dropping it into the launcher's account dialog.
- On first play, download the pinned Minecraft files from Mojang and verify their hashes before Horizon prepares the game.
- Launch the game with the token session without adding that account to Horizon's account list.

### Launcher 0.9.3

- Add token and cookie sign-in, plus first-run Minecraft file downloads for token accounts.
