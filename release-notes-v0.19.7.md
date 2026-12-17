## Download

You only need the **launcher**. It downloads the client itself and keeps both up to date.

| Your computer | File |
| --- | --- |
| Mac with Apple silicon (M1 or newer), macOS 13 or newer | [**`Mors-macOS-arm64.dmg`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.7/Mors-macOS-arm64.dmg) |
| Windows, 64-bit | [**`Mors-Windows-x64.zip`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.7/Mors-Windows-x64.zip) |
| Linux, 64-bit, glibc 2.39 or newer | [**`Mors-Linux-x64.tar.gz`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.7/Mors-Linux-x64.tar.gz) |

There is no build for Intel Macs. The other files on this release are used by the launcher; “Source code” is added by GitHub and is not an app.

## What's new in 0.19.7

### Stealth Tunnel: a stretch at a time, at a run

- **Dig first, seal after**: the tunnel is dug a whole stretch ahead (24 steps by default), then you run back to its start and walk through again looking back, putting every block where it was. The stretch ends early when the inventory has no room left for what the next blocks drop.
- **Much faster**: no more waiting on each block. Digging keeps a sprint, the camera only has to be roughly on the block, several blocks can be broken in one tick, and placing does not wait for the server between blocks. Blocks the server refuses are placed again, and you walk back for any that fell out of reach.
- **Speed settings**: stretch length, sprint, blocks per tick, place delay and turn speed.
- **Quieter view**: the way ahead is a thin red line, the open blocks and hazards are thin outlines, and only hazards beside the way are shown. Each kind of hazard has its own switch; bedrock is off by default.
- **No more false stops**: where the world differs from what its seed predicts, the block that was actually there goes back, instead of pausing for a block you do not have.
- **New `.tunnel seal`**: stop digging, seal what is open, then turn the module off.
- Picks now come to the hotbar in one swap, and the HUD card shows the stretch (`Segment 5/24`) and how many blocks are still unsealed.
