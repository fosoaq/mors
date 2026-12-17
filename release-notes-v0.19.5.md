## Download

You only need the **launcher**. It downloads the client itself and keeps both up to date.

| Your computer | File |
| --- | --- |
| Mac with Apple silicon (M1 or newer), macOS 13 or newer | [**`Mors-macOS-arm64.dmg`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.5/Mors-macOS-arm64.dmg) |
| Windows, 64-bit | [**`Mors-Windows-x64.zip`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.5/Mors-Windows-x64.zip) |
| Linux, 64-bit, glibc 2.39 or newer | [**`Mors-Linux-x64.tar.gz`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.5/Mors-Linux-x64.tar.gz) |

There is no build for Intel Macs. The other files on this release are used by the launcher; “Source code” is added by GitHub and is not an app.

## What's new in 0.19.5

### Stealth Tunnel — Complete Redesign for Long-Distance Nether Travel

**Stealth Tunnel** has been rebuilt from the ground up for invisible, zero-trace travel across long distances—especially right beneath the Nether bedrock ceiling (`Y=120–122`) where every block covers 8 blocks in the Overworld.

### Dedicated Local Corridor Planner & Locked Altitude

- **No more Baritone detours**: Stealth Tunnel now uses its own fast local A* corridor planner instead of delegating to Baritone, so it no longer drops down into open Nether caverns or searches for surface paths.
- **Altitude modes (`Altitude`)**:
  - **Keep current Y** *(default)*: locks onto the exact height where you enable the module (e.g. right under Nether bedrock) and ignores the destination waypoint's Y coordinate, traveling straight to `(X, Z)` and sealing cleanly upon arrival.
  - **Custom Y**: moves to and holds a chosen altitude throughout the journey.
  - **Match target Y**: reaches the exact `(X, Y, Z)` of the target.
  - **Allow Y detour**: stays on your locked Y whenever possible, and only dips 1–2 blocks temporarily if a solid wall of bedrock or lava blocks the entire horizontal plane, then immediately climbs back.
- **Proactive hazard avoidance**: scans loaded chunks ahead and routes smoothly around threats *before* breaking into them, keeping straight lines with a turn penalty instead of stair-stepping zig-zags:
  - **Lava & water buffer**: enforces a 1-block solid rock buffer around every liquid block so lava pockets are never exposed or plugged.
  - **Bedrock & unbreakables**: steers cleanly around uneven bedrock near the Nether ceiling.
  - **Caves & drops**: stays buried inside solid rock rather than breaking into open air pockets or stepping over voids.
  - **Falling ceilings**: avoids digging beneath gravel or sand so collapses never break natural terrain parity.
  - **Unrestorable blocks**: in Strict Stealth mode, routes around blocks that cannot be restored 1-to-1 with your current tools.

### Guaranteed Exact Backfill & Visual Camera Movement

- **Visible, human-like turns**: your camera visibly rotates (`Smooth` with configurable `Turn speed` or `Snap`) to aim at each block before digging, turns around after each `Backfill stride` (default 2 blocks) to look down the tunnel behind you, places each block against a genuinely visible neighbor face, and turns smoothly back forward.
- **Server-confirmed placement (zero missed holes)**: dug blocks are recorded *before* breaking—including block orientation such as `basalt[axis=y]`—and verified against the world seed when `Verify by seed` is enabled. A cell is never removed from the backfill queue until the server actually confirms the block is solid in the world; rejected placements retry automatically across alternative visible faces, and a hard reach barrier prevents walking out of reach of any unsealed block.
- **Strict Stealth by default**: `Strict stealth` requires the exact original/seed block for every cell and hides non-stealth options (`Fallback block` and `Emergency plug`) so a wrong block is never silently substituted into a seed-checked chunk. If an exact block is missing or placement is repeatedly refused, the module pauses immediately with a clear notification rather than leaving a hole behind.
- **Clean arrival & movement isolation**: reaching the destination settles your position and seals the trailing cells behind you before stopping; while active, Stealth Tunnel holds exclusive control over walking keys so an enabled Auto Run cannot push you backward during a backfill turn.

### Zero-Trace Mending Repair & Drop Protection

- **Carried XP ore repair**: in addition to **XP bottles**, Stealth Tunnel can now heal a damaged Mending pickaxe using carried Silk-Touch XP ores (prioritizing Emerald, Diamond, Nether Quartz, Lapis, Redstone, Coal, Sculk, and Nether Gold) paired with a non-Silk-Touch pickaxe. It places each ore inside your empty tunnel pocket, breaks it with the non-Silk pickaxe, absorbs the XP into your offhand Mending pickaxe, checks inventory space for the drops, and leaves zero trace in the tunnel walls.
- **Tool & safety guards**: prefers Silk Touch pickaxes for digging, automatically switches to a shovel for soul sand/soil, pauses on damage (`Pause on damage`), enforces `Min durability`, and monitors `Min free slots` so dropped blocks are never left entombed behind you.

### Shulker Box Automation

- **Smart pre-placement peeking**: reads carried shulker box contents directly from your inventory to pick the right box on the first try before placing anything.
- **Zero-trace placement**: places the shulker box on the floor of the open 2x1 tunnel pocket facing upward so its lid always opens into empty air without touching walls or ceiling.
- **Automatic overflow stashing (`Stash overflow`)**: when free inventory slots run low, stashes mining and Mending drops (such as quartz, coal, flint, and duplicate block stacks) into a shulker with free space while protecting tools, armor, food, totems, XP supplies, shulkers, and queued backfill blocks.
- **Automatic restocking (`Restock supplies`)**: pulls XP bottles, XP ores, spare pickaxes, or missing exact backfill blocks from carried shulker boxes before pausing.
- **Lossless recovery**: closes the container, breaks the shulker box, walks to the drop if needed, and refuses to move on until your shulker count in inventory is confirmed restored (pausing with the exact coordinates if anything prevents pickup).

### 3D Corridor Overlay, Native HUD Editor Widget & Commands

- **Native HUD Editor integration**: Stealth Tunnel now has its own frosted-glass HUD component placed top-left below the watermark and info bar by default. Drag, resize, restyle, or right-click it in the HUD editor to toggle individual fields (`Target & distance`, `Overworld equiv`, `Locked Y`, `Queue & sealed`, `Pickaxe durability`, `Shulker boxes`), with live preview support when the module is off.
- **3D visual preview (`3D corridor & hazards`)**: renders the planned corridor line ahead, color-coded avoided hazards behind walls (lava, bedrock, falling gravel, caves), queued/confirming backfill cells behind you, and active placed shulker boxes.
- **Updated `.tunnel` commands**: `.tunnel wp [name]`, `.tunnel goto <x> [y] <z>` (accepts 2D `<x> <z>` to keep current Y), `.tunnel straight`, `.tunnel resume`, `.tunnel list`, `.tunnel status`, `.tunnel clear`, and `.tunnel stop`.

### Launcher

- Updated the embedded Profiles module catalog to match the redesigned Stealth Tunnel settings.
