## Download

You only need the **launcher**. It downloads the client itself and keeps both up to date.

| Your computer | File |
| --- | --- |
| Mac with Apple silicon (M1 or newer), macOS 13 or newer | [**`Mors-macOS-arm64.dmg`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.3/Mors-macOS-arm64.dmg) |
| Windows, 64-bit | [**`Mors-Windows-x64.zip`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.3/Mors-Windows-x64.zip) |
| Linux, 64-bit, glibc 2.39 or newer | [**`Mors-Linux-x64.tar.gz`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.3/Mors-Linux-x64.tar.gz) |

There is no build for Intel Macs. The other files on this release are used by the launcher; “Source code” is added by GitHub and is not an app.

## What's new in 0.19.3

### Seed Cracker, Seed ESP and Hunt

- **Seed Cracker** finds the world seed: it reads it at once in a single-player world and otherwise works it out from what you see (temples, End cities and pillars, fortresses, eyes of ender, ore and mineshaft clues). Found seeds are kept per world; `.seed` shows and sets them.
- **Seed ESP** and **Hunt** use the seed to show structures, biomes, spawners and **any block you choose** (not only a fixed list), and drop a block from the view once you have mined it.
- Choose exactly where items and enchanted books are looked for: per structure, dropped items, or librarians (`.esp sources`).

### Stealth Tunnel

- Digs a 2x1 tunnel, or a 1x1 one crawling, to a waypoint, to coordinates or straight ahead, and fills it in behind you with the blocks the world seed says were there, so it leaves no trail.
- Prefers a Silk Touch pickaxe, stops before the pickaxe breaks, and repairs a Mending pickaxe from XP bottles or from nearby XP ore. `.tunnel` controls it.

### Improved

- **Auto Eat** can choose food by how much it restores and eat at the right moment.
- **Kill Aura** can pause mining, break shields with an axe, keep a minimum cooldown, jitter its aim and aim at the closest point of the target.
- **Free Look** can turn the camera or the player, stay in first person, ignore the yaw limit, lock axes, invert them and be steered with the arrow keys.
- **No Status Effects** also removes the Darkness effect.
- **Auto Reconnect** is also found as Auto Rejoin and knows more ban, restart and kick messages.

### New modules

- **Auto Run**, **Silent Sneak** (sneaks for the server and, if you like, shows it on your own model and camera), **Hearing Ranges** (what sculk sensors and wardens can hear), **Enchant Reveal** (finds the enchanting seed quickly and puts your item back), **Inventory Sort**, **Inventory Sweep** and **Chat Log** (`.chatlog`).
