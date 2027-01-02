## Unreleased

## 0.10.0

- Choose between Minecraft versions directly from the Play page's version menu or from Versions. The active Minecraft version appears next to Mors on Play, on every release in Versions, and in Discover.
- Filter releases on the Versions page by Minecraft version, and keep builds for different Minecraft versions side by side when updating.
- Discover now searches Horizon's registry and Modrinth for the Minecraft version of the selected Mors build.
- Switching between Mors builds no longer downgrades the launcher helper or auto-updates backwards when a newer build is already installed.

## 0.9.16

- Switching a mod off on the Mods page now really turns it off in the game. Before, switching off a first-party mod kept it in the active build until a manual Build, a native mod from the catalogue could stay enabled in the game, and a Modrinth mod whose slug differed from its mod id showed as off and did not turn off.

## 0.9.15

- EMI and Horizonmatica show up only when they are ready. A new version appears in Discover and downloads once Mors has the game built with it, a few minutes after it comes out, and then goes into the game by itself: no Build to press for them. The same goes for a mod you turn on and for a new Mors. Before, a new version of an installed mod could arrive unbuilt and wait for a Build.

## 0.9.14

- Build takes ready files for a new version of EMI or Horizonmatica that came out after your Mors release, with no mod tools and no compile. Before, such a version was built on your computer until the next Mors release. The launcher now reads the release's list of ready builds again when the one it noted at install has none for your mods.

## 0.9.13

- The ready build with EMI and Horizonmatica is one for both: whichever of them you turn on is taken ready, and the one you did not turn on rests in the game, switched off. Turning a mod on later takes a Build again, which is just as quick.

## 0.9.12

- Build takes ready files for EMI and Horizonmatica: when the Mors release has the game already built with the mods you turned on, it downloads a few megabytes and puts them together in a moment, with no mod tools (about 430 MB) and no compile. A mod that has no ready files still builds on your computer, as before.

## 0.9.11

- On a Mac, a game started with a token or cookie account is Mors again in the Dock, in Cmd+Tab and in the menu bar, with Mors' icon, not "horizon-client" with the terminal's icon.

## 0.9.10

- With a proxy on, the count of players in Horizon is now asked through it too, so your own address no longer reaches Horizon's server for it. Server pings already went through the proxy.

## 0.9.9

- Play works again for token and cookie accounts. It could stop with "isn't registered by the launcher", usually after an update, and nothing short of playing with a Microsoft account got it going.

## 0.9.8

- One update instead of two: when a release brings a new game and a new launcher, both download by themselves, the small launcher first, and a single chip in the window's bar shows how far the whole update is. Its panel names each part and links what is new in it. The sidebar card is gone.
- "Restart to update" works at any time: downloads now resume where they stopped, so restarting while the game still downloads loses nothing.
- New releases are found in a fraction of a second, and the check starts before the window opens. The launcher looks every minute while open and again when you come back to it, without using GitHub's request limit.
- Play is never held up: a press during the start or while an update installs plays as soon as it can.
- Versions has a Launcher tab with what every launcher version changed, at any time and offline.
- A soft sound once an update that came out while the launcher is open is ready. Never on start, never during a game; Settings → Updates turns it off.
- Windows and Linux: the account and Settings sit on the left of the window's bar, away from the window buttons. Linux desktops that leave the window frame to the app now get window buttons and resizable edges.
- Screenshots appear as soon as they are taken, and the gallery scrolls through all of them without a "Show more" button.
- The log shows every line, not only the last 400. Text can be selected with the mouse (double click a word, triple click a line) and copied with the system's shortcut. The wheel scrolls the page until the whole log is in view, then the log.
- Switching between Screenshots, Log and Build no longer moves the buttons.

## 0.9.7

- Updated the Profiles module catalog for the Stealth Tunnel speed settings (stretch length, sprint, blocks per tick, place delay) and its hazard marks.

## 0.9.6

- Updated the Profiles module catalog for the redesigned Seed ESP block scan radius and the overhauled Villager Roller settings (searchable enchantment and trade item pickers, workstation selector, and trade side filter).

## 0.9.5

- Updated the Profiles module catalog for the redesigned Stealth Tunnel settings (altitude locking, strict stealth backfill, hazard avoidance, and shulker box controls).

## 0.9.4

- Run multiple game windows at the same time from Play or Accounts, with a live running-windows bar showing each account, proxy, elapsed time, and an individual close button. Running windows remain tracked if you reopen the launcher.
- Assign a persistent proxy (or Direct) to each account on the Accounts page; each launched window stays isolated to its own account and proxy.
- Token and cookie accounts enable the Play button directly without requiring a Microsoft sign-in first.
- Microsoft device-code sign-in opens `https://www.microsoft.com/link` without `?otc=` to avoid first-party OAuth consent errors.

## 0.9.3

- Sign in with a pasted Microsoft access token, refresh token or cookie export. The launcher renews tokens and downloads missing vanilla game files when needed.

## 0.9.2

- An account without a skin of its own shows a head instead of a placeholder in the account list and at the top of the window.

## 0.9.1

- Signing in and switching accounts no longer go through the proxy: a proxy that blocks Microsoft's addresses made the launcher say it could not reach Microsoft. Only connections to game servers use the proxy.
- The Wardrobe follows the chosen account: an offline account shows its own name and default skin, and says cosmetics need a Microsoft account.
- Accounts without a skin of their own show the game's real default skin instead of a drawn placeholder.

## 0.9.0

- No access token any more: Mors' releases, profiles and mods come from the public repository. A token an older launcher kept is removed at the first start.
- Release files download through GitHub's public links, so frequent update checks no longer run into GitHub's request limit.
- Settings → About opens the licences of the libraries the launcher is built with.
- Discover reads Horizon's own registry, which is back online: its mods, packs and shaders install again, native mods included.
- Mods carry one tag at most, the same on every page: Native (a change takes a Build) or Ported (a Java mod, parts of it may not run). Hover it for what it means. Mors' own mods stand under their own heading in Discover instead of wearing badges.

## 0.8.0

- Baritone now comes built directly into Mors on every platform ("Built for this game") with its own On/Off switch in Library → Mods that takes effect without rebuilding.
- Optional first-party mods (EMI, Horizonmatica) are no longer installed for everyone by default: they appear pinned at the top of Discover → Mods, and update in the background from Mors' signed mod feed for players who have them installed.
- After a Mors or mod update, Play switches straight to "Build and play" when enabled native mods wait for a build, and Build always compiles against the newly installed Mors version.
- On Windows, building native mods no longer flashes console windows for each crate compiled.

## 0.7.2

- Native mods in Library show their own picture and description (Baritone, EMI, Horizonmatica), read from the mod file. Pressing one opens its page, as for other mods, with the author, licence, links and credits from the mod file.

## 0.7.1

- Build prepares the game's files for the mod build itself, so a first Build on a computer that has not built before works. Before, it stopped saying the base was not prepared.

## 0.7.0

- Mors can bring native mods with it. Baritone and EMI are in the release and come with the first Build; Horizonmatica comes turned off, turn it on in Library if you want it. A mod you removed is not added again, and a newer version of one you have replaces the old file and keeps its switch.

## 0.6.5

- A new file of a native mod (an update of EMI or Baritone, say) replaces its older versions and keeps its switch. Library shows a mod as built only when this version is the one in the build.

## 0.6.4

- Play keeps the game you built with your mods: before, every Play went back to the game without them.
- Build has one panel on Play and Library: the steps with a bar, the log (copy it, open it whole, show its folder) and what happened to each mod. A mod that does not build is left out and the rest still builds.
- With mods waiting for a build, the Play button builds first ("Build and play").
- Drop mods, resource packs and shaders on the Library window to add them. The lists update by themselves when files come or go.
- On a Mac, the game shows as Mors with the Mors icon, and updating the launcher keeps its place in the Dock.
- The wheel over the log no longer moves the page behind it. Closing the window during a build asks first.

## 0.6.3

- Mods you made or downloaded yourself work now: put a native mod (.hmod) in the mods folder and press Build. The launcher builds it into the game beside Mors. The first build downloads Mors' mod tools (about 430 MB).
- You can build while you play: the new build starts with the game's next launch.
- Mods from Horizon's temporary download mirror can be installed from Discover.
- Native mods have a switch, like Mors. Mods that need no build move to the right folder by themselves.
- Every tab has one "Open folder" button that opens its own folder.
- While a game runs, another installed version can be started as a second game from the version menu.

## 0.6.2

- The library lists the native mods built into the game beside Mors. They come and go with the game's build, so they have no switch.

## 0.6.1

- On Windows the window moves again, and it has its minimize, maximize and close buttons.
- Signing in works before Mors is installed: the launcher downloads only what the sign-in needs.
- On Windows the game no longer opens a console window beside itself.
- On Windows the launcher has its icon.

## 0.6.0

- A launcher update now says so: a card on every page tells you it is out, downloading or ready.
- A downloaded update goes in when you close the launcher. You can also update at once.
- After an update the launcher says it was updated and shows what changed.
- Updates of Mors download beside the game and go in once it is closed. Play never waits for them.
- "Check for updates" also reports a newer launcher, and a failed update says why.
- The log on Play shows long lines whole, follows the newest ones and keeps its buttons on screen.
- Deleting works for every version, the selected one too. Release notes show only what's new.
