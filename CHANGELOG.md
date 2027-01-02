# Changelog

What changed for players in each Mors release. The launcher shows a release's section as "What's new"; the
launcher's own changes are in `launcher/CHANGES.md`. Releases before 0.19.9: https://github.com/fosoaq/mors/releases.

## Unreleased

## 0.37.0

Mors now runs on Minecraft 26.4.1, and the launcher lets you switch between Minecraft versions without losing your worlds, settings or profiles.

### New
- **Minecraft 26.4.1**: updated Mors and Baritone to the latest Horizon build for Minecraft 26.4.1.

### Improved
- **Velocity**: adapted explosion knockback handling to Minecraft 26.4.1.
- **Server Spoof**: now identifies itself as the latest official Horizon build for Minecraft 26.4.1.

## 0.36.1

### Fixed
- **Kill Aura**: a baby zombie (and any other hostile baby) is hit again; "Ignore babies" now skips only young animals and villagers.

## 0.36.0

Seed Cracker finds the seed in a fraction of a second once it has enough clues, and it no longer slows the game down.

### Improved
- **Seed Cracker**: the search is about a hundred times faster (a typical case takes well under a second instead of tens of seconds), runs on fewer cores at a low priority and stops at once when you change world. It also ends as soon as the server's hash confirms a seed.
- **Seed Cracker**: the window and the HUD now say what stage you are at, what is still missing (End pillars, structure clues) and where to look next, with a progress bar and a checklist. Everything in the window follows the Language setting.
- **Seed Cracker**: clues and seeds are kept in the folder shared by all accounts and windows. A seed cracked on one account is known on the others at once, and a second window picks up the first one's clues within a second instead of overwriting them.
- **Seed Cracker**: looks at loaded chunks more often and in small steps, so clues appear sooner and the game does not stutter while it scans.

### Fixed
- **Seed Cracker**: on a server that sends no seed hash, clues of every such server were mixed into one world and the result was always "no vanilla seed matches". The window now says the server hides its hash, and such entries left by earlier versions are dropped.

## 0.35.0

### Improved
- **Language**: the title screen (main buttons, corner tooltips and the motto) now follows the Language setting and speaks Russian.

## 0.34.0

### Improved
- **Language**: command replies (`.help`, `.t`, `.set`, `.settings`, `.bind`, `.modules`, `.friend`, `.wp`, `.marker`, `.inv`, `.songs`, `.admin`, `.seed`, `.esp`, `.tunnel`, `.chatlog`, `.swarm`, `.profile`, `.proxy`) and client chat messages now follow the Language setting and speak Russian. Command keywords and module ids stay English. The title screen is still English.

## 0.33.0

### Improved
- **Language**: notices on the HUD (module toggles, profile changes, Combat, World, Auto Fish, Notebot, Villager Roller, Stealth Tunnel, Anti Vanish and others) now follow the Language setting and speak Russian. Command replies and the title screen are still English.

## 0.32.0

### Improved
- **Language**: the HUD and its editor, with every element, label, unit and setting, now follow the Language setting and speak Russian. Notices, command replies and the title screen are still English.

## 0.31.1

A fix in the launcher; the game is the same as in 0.31.0.

## 0.31.0

### Improved
- **Language**: the Accounts, Proxies and Profiles windows, with their dialogs and messages, now follow the Language setting and speak Russian. The HUD, notices and command replies are still English.

## 0.30.2

A fix in the launcher; the game is the same as in 0.30.1.

## 0.30.1

A fix in the launcher; the game is the same as in 0.30.0.

### Improved
- **EMI and Horizonmatica**: a new version of either now gets its ready build on the Mors release soon after it comes out, so Build takes it in a moment without waiting for the next Mors release.

## 0.30.0

### Improved
- **EMI and Horizonmatica**: each release carries one ready build with both, a few megabytes, in place of one for each combination. Build in the launcher takes it for whichever you turned on.

## 0.29.0

### Improved
- **EMI and Horizonmatica**: every Mors release now carries the game built with them, one file for each combination you can turn on. Build in the launcher takes it in a moment instead of downloading the mod tools and compiling.

## 0.28.0

The menu speaks Russian.

### New
- **Language**: a new setting in Click GUI. Auto follows the game's language, or choose English or Russian. In Russian the menu shows every module's name and description, every setting with its options, the categories, the search box and the list windows; whatever is not translated stays in English. Search finds a module by its English or its Russian name.

## 0.27.2

### Fixed
- **Ambience**: with Weather set to clear, the rain splashes on the ground and the rain sound are gone too, and with rain or thunder chosen in clear weather they appear as in real rain. No Render's Weather hides them as well.

## 0.27.1

### Improved
- **Menu**: a list of free text (Spammer's lines, Anti AFK messages, names, servers) opens as a field with an Add button and a row per entry with a button that removes it, so a new line no longer has to be typed into a search. In the module's settings the list shows its first entry and how many follow.

### Fixed
- **Spammer**: its repeated lines were hidden from the chat by Better Chat's Anti spam, so only the first one showed. They stay in the chat now.

## 0.27.0

### Improved
- **Menu**: panels, the search, the logo and the buttons that lie over each other no longer show through each other. The one you press comes to the front, and one that covers another is filled in; the one behind keeps its glass, and the pointer reaches only what is on top.
- **Menu**: a panel's list ends above the search or the buttons when you put them under it, so it no longer runs below them to the bottom of the screen, and it grows back when they move away.
- **Font**: Onest is the one font of Mors' menus, windows and HUD, for everyone. The Font setting in Title Screen is gone, and a font chosen before is no longer used. Game font stays.

### Fixed
- **Click GUI**: dragging the Size slider no longer makes the menu jump between its smallest and largest size. The menu keeps its size while you drag and takes the new one when you let go.

## 0.26.0

### New
- **Game font**: a new Title Screen setting. Minecraft keeps the game's own font on its screens, chat and text, while Mors' menus, windows and HUD stay in the Font you chose. Switching fonts is now instant, with no resource reload.
- **Module lists**: every list setting offers all of its kind to choose from: mobs (Auto Nametag, Auto Breed, Flamethrower, No Interact, No Mining Trace), sounds (Sound Blocker), packet names (Packet Logger and Canceller), modules (Auto Disable), and every block and item list.

### Improved
- **Text fields**: the menu's search and settings, the Accounts, Proxies and Profiles windows and the pickers take the system shortcuts: select all, copy, cut, paste, arrows, Home and End, Shift to select, and Option or Ctrl to move and erase by a word (Command to the start or end of the line).
- **Menu**: lists of free text (names, chat lines) keep what you type as you typed it.

### Fixed
- **Menu**: the letter of a key chosen as a module's bind is no longer typed into the search.
- **Settings**: Game font (Title Screen), Ghost look and the seed ore settings (Xray) and Mine above railings (Highway Builder) were never shown in the menu; they appear now.

## 0.25.3

### Fixed
- **Sprint**: pressing forward twice starts a sprint again, and the sprint goes on after the sprint key is let go, as in Horizon without Mors. Baritone no longer holds the game's sprint off while it is not walking a path.

## 0.25.2

### Fixed
- **Interface text**: the fonts built into Mors (Inter, Onest, Manrope and the others) now carry their kerning pairs, so letter pairs like "AV", "To" and "Ty" in the menus, the click GUI and the HUD are tightened the way the fonts were drawn.

## 0.25.1

### Fixed
- **Logout Spots**: the game no longer freezes a few seconds after joining a server whose player list shows a latency of 0 (Hypixel, for one) when a player moves out of sight.

## 0.25.0

### New
- **Baritone**: the new `renderCachedChunks` setting (`/b set renderCachedChunks true`) draws the chunks Baritone remembers from earlier visits where the server sends none, see-through at `cachedChunksOpacity` (0.5 by default). They are replaced by the real chunks as they load.

## 0.24.2

### Fixed
- **Interface text**: a damaged or malicious font in a server's resource pack could crash or freeze the game while its letter spacing was read. Fonts are now read within fixed limits, and the memory kept for letter spacing is freed when resources reload.

## 0.24.1

### Improved
- **Server Spoof**: a Horizon server is now told the name of the latest official Horizon build, as an official client tells it, instead of an internal build name. It is always on and has no setting.

## 0.24.0

### Improved
- **Interface text**: letters in the menus, the click GUI and the HUD are spaced the way the font was drawn, with its kerning pairs and without rounding every letter to a whole pixel, so lines no longer look uneven.

## 0.23.1

Mors now runs on the Horizon game build of 19 December, with the game fixes it brings.

### Improved
- **Inventory Sort**: the sort key is now the game's own sort key, set in the controls next to the other keys.

## 0.23.0

### New
- **Stealth Tunnel**: a new `Tunnel size` setting, 1x1. The tunnel is one block high and the player crawls through it under a solid roof: about half as fast as 2x1, nearly as fast with Swift Sneak III on the leggings, and half the wear on the pickaxe. A carried trapdoor lets the player down into the crawl and is picked up again. Steps up and down, shulker boxes and sealing work in it too.

## 0.22.6

### Fixed
- **Baritone**: paths are walked at sprinting speed again, about a quarter faster than the walking pace they had dropped to.
- **Baritone**: after a long fall landed with a water bucket, the water is picked up even when the game is slow to show the emptied bucket, and the path goes on instead of stopping with "No path to the goal was found".

## 0.22.5

### Fixed
- **Stealth Tunnel**: after a pickaxe repair, or a pause in the middle of one, the off hand is given back as it was: a block no longer ends up there in place of an empty hand or the item that was in it.

## 0.22.4

### Fixed
- **Stealth Tunnel**: when a mob stands in a cell that has to be sealed, it waits for the mob to leave and then goes on. If the mob stays, the pause says a mob is in the way instead of blaming the server.
- **Stealth Tunnel**: when the pickaxe needs repair right at the start and no cell is open beside you for the XP ore, it digs one out of the wall, seals it later, and carries on. If there is nowhere safe to dig, it says there is no room.

## 0.22.3

### Fixed
- **Stealth Tunnel**: repairing the pickaxe with carried XP ore no longer leaves a hole in the sealed tunnel where the ore stood.
- **Stealth Tunnel**: a tunnel that ends while the pickaxe needs repair is sealed to the end.

## 0.22.2

### Fixed
- **Stealth Tunnel**: at a cave edge or a step it could walk back and forth for ever and leave the tunnel open. It now ends the stretch there and seals it.
- **Stealth Tunnel**: goes back for drops it ran past, so they no longer end up sealed inside the rock and missing when the tunnel is closed.

## 0.22.1

A fix in the launcher; the game is the same as in 0.22.0.

## 0.22.0

X-Ray and Infinity Miner can use the world seed to find ores, even the ones a server hides from you.

### New
- **X-Ray**: the new "Ores by seed" switch draws boxes where the world seed puts ancient debris, diamonds and emeralds, through any rock. The list of ores and how far it looks are yours to change.
- **Infinity Miner**: with "Ores by seed" on (the default) it also goes to the ores the seed predicts. It needs the world seed, which Seed Cracker finds or takes from you.

## 0.21.1

### Fixed
- **Claim ESP**: the `/claims` commands it sends on its own no longer show up when you press the up arrow in chat.

## 0.21.0

Claim ESP has a new look: see-through walls you can read from anywhere inside your claim, with three styles to choose from and settings for everything you see.

### New
- **Claim ESP**: three styles in the `Style` setting. `Wall` (the default) is a see-through wall with a grid, `Lines` draws lines alone like chunk borders, `Fence` is a low fence that follows the ground.
- **Claim ESP**: settings for which land shows, the spacing and width of the lines, fill, height, a line on the ground, what shows through blocks, and how far borders are drawn.
- **Claim ESP**: the ground under your borders is remembered for each server and account, so the fence keeps its shape after you leave.

### Improved
- **Claim ESP**: borders of a large claim no longer disappear when you stand in its middle.

### Fixed
- **Claim ESP**: lines no longer grow thicker in a circle around you as you come closer to a border.

## 0.20.5

### Fixed
- **No Jump Delay**: no longer gets you set back on servers when you jump onto a higher block or up from a partial one.

## 0.20.4

### Fixed
- **Inventory Sweep**: did nothing when you held Shift and dragged the mouse over slots. It now quick-moves every stack you sweep over.

## 0.20.3

### Improved
- **Claim ESP**: lines get thinner as you step away, and the grid fades with distance, so a claim no longer turns into a solid sheet of colour.

### Fixed
- **Claim ESP**: the grid of some walls could show only its level lines, as stripes instead of squares.

## 0.20.2

### Fixed
- **Profiles**: warnings about settings a profile had from another version of Mors (`has no setting ...`) kept coming back while you played; they are no longer shown.
- **Villager Roller**: the enchantments picked before 0.19.6 were not carried over to the new list; they are now.

## 0.20.1

### Fixed
- **Auto Tool**: did nothing when you dug with the mouse; it now takes the fastest tool.
- **Auto Clicker, Multitask, Auto Weapon, Spear Kill, Sword Block**: saw a gamepad's buttons but not the mouse's; they now work with the mouse.
- **Kill Aura and Aim Assist**: their "only while attacking" settings now see the mouse button.
- **Baritone**: could not break many plants and other thin blocks, such as vines, mushrooms, kelp and carpets.

## 0.20.0

Claim ESP now shows your own land however far away it is.

### New
- **Claim ESP**: draws all your claims, not only the chunks around you. What the claim map has shown is remembered for each server and account, so a claim you have walked once keeps its exact shape from any distance. A part not seen yet with an uneven shape shows as a dim dashed box.

### Improved
- **Claim ESP**: claims are drawn like a selection in a world editor: thick frame lines over the full height of the world, a grid with a line every block near you, faint through blocks, and no lines between your own chunks. Filled walls are now off by default, and the Height setting is gone.

## 0.19.11

### Fixed
- **Claim ESP**: no longer fills the chat with the claim map's title line.

## 0.19.10

### Fixed
- **Window title**: shows Mors from the first frame and updates in singleplayer with the active player name instead of starting as Horizon.

## 0.19.9

A fix in the launcher (0.9.9); the game itself is the same as in 0.19.8.

- Play works again for token and cookie accounts. It could stop with "isn't registered by the launcher", usually after an update, and nothing short of playing with a Microsoft account got it going.
