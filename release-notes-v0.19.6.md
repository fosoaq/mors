## Download

You only need the **launcher**. It downloads the client itself and keeps both up to date.

| Your computer | File |
| --- | --- |
| Mac with Apple silicon (M1 or newer), macOS 13 or newer | [**`Mors-macOS-arm64.dmg`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.6/Mors-macOS-arm64.dmg) |
| Windows, 64-bit | [**`Mors-Windows-x64.zip`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.6/Mors-Windows-x64.zip) |
| Linux, 64-bit, glibc 2.39 or newer | [**`Mors-Linux-x64.tar.gz`**](https://github.com/fosoaq/mors/releases/download/mors-v0.19.6/Mors-Linux-x64.tar.gz) |

There is no build for Intel Macs. The other files on this release are used by the launcher; “Source code” is added by GitHub and is not an app.

## What's new in 0.19.6

### Seed ESP & Hunt — Complete UI/UX Redesign

- **Spacious two-column layout**: rebuilt the Seed ESP & Hunt picker from scratch (`1040 × 760` responsive design layout) with a roomy content browser on the left and a dedicated Inspector + Tab Settings sidebar on the right. Every tab label, button, switch, and status pill fits cleanly with no clipped text.
- **Zero-flicker hover & sticky Inspector**: moving the pointer between icons no longer flashes the instruction text. Keybind hints stay anchored in a static bottom legend bar, hover hitboxes span tile gaps seamlessly, and the right-hand Inspector keeps displaying the last hovered target (with a 44×44 preview and direct `ESP` / `Hunt` toggle buttons).
- **Much larger icons & readable named cards**:
  - **Blocks, Items, and Mobs** now use large `62 × 62` tiles with crisp `38 × 38` icons (up from `16 × 16`), with technical-only blank block/mob tiles cleaned up or mapped to real icons.
  - **Structures, Biomes, and Loot Books** use named 2-column cards showing the icon, full name, dimension/source subtitle, and `ESP` / `HUNT` badges so you never have to hover over identical icons blindly.
  - **Online Players** appear in their own top section on the Mobs tab as named cards with live player heads.
- **Live player head skins**: fixed player heads in the Seed ESP picker showing default skins instead of players' real skins. Heads now resolve live downloaded skins directly from the game's texture atlas (`atlas.object_skins`) and keep tab-listed skins uploaded while the picker is open.
- **Clearer & wider block scan radius**: replaced the cryptic `4 ch` setting with a clear stepper showing both blocks and chunks (default **128 blocks / 8 chunks**, adjustable from **64 to 384 blocks / 4 to 24 chunks**), with faster loaded-chunk scanning (`8` chunks/tick) and automatic far-chunk cache pruning as you travel.
- **Seed-accurate Loot Books only**: removed villager/librarian book tracking and background trade-stream rolling from Seed ESP (since villager rolls cannot be known per villager from the world seed). The **Loot Books** tab focuses strictly on seed-predicted enchanted books in structure loot chests, and its **Found** view lists discovered chests with coordinates, distances, and one-click Hunt compass pinning.
- **Collapsible source filter drawers**: on the **Items** and **Loot Books** tabs, source filters now live in a clean summary bar with a toggleable filter drawer (`All`, `None`, `Ground only`, `Chests only`, and individual structures).

### Villager Roller — Searchable Pickers & Any-Item Rolling

- **Searchable modal pickers**: replaced the cramped inline 39-chip enchantment list with Block-ESP-style searchable modal windows (`All` / `Chosen (N)` tabs, search, icons, toggle switches, `Clear`, and `Reset`) for both **Enchantments** (with `Max I–V` tags) and **Trade items** (populated with every game item).
- **Roll any villager trade item & profession**: Villager Roller is no longer limited to librarians and enchanted books.
  - Supports **all 13 vanilla job-site workstations** (`Lectern`, `Composter`, `Fletching Table`, `Blast Furnace`, `Grindstone`, `Smithing Table`, `Brewing Stand`, `Cartography Table`, `Smoker`, `Barrel`, `Cauldron`, `Stonecutter`, `Loom`) with **`Auto`** detection from the villager's profession, crosshair block, or hotbar/inventory.
  - Automatically equips the best matching hotbar tool (`_axe` for wooden workstations, `_pickaxe` for stone/metal workstations) so stone/metal blocks always drop cleanly.
  - Matches both **villager sells** and **villager buys** offers (configurable via **Trade side**: `Any`, `Villager sells`, `Villager buys`) under **Max cost**, and also matches enchanted gear offers.

### Launcher

- Updated the embedded Profiles module catalog to match the updated Seed ESP and Villager Roller settings.
