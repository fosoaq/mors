## What's new in 0.18.1

### Fixes

- The proxy check works again: it no longer reports "No answer" for a proxy that is fine.
- Server addresses with an SRV record resolve even when the proxy refuses DNS traffic, so a server no longer opens on the wrong port.
- Signing in and switching accounts no longer go through the proxy; only game servers do. The account shown in the game follows the launcher's choice.
- Skins: players and the menu show real skins and the game's default skins instead of a placeholder. The Wardrobe follows the chosen account, offline ones included.
- Better Tab shows the ping again.
- Snapping of module panels and HUD components is calmer: components only snap to neighbours they sit next to.
- The main menu is laid out in GUI pixels again, as the game's own, so it follows the GUI scale. Its text, icons and corner buttons are larger and readable at GUI scale 2 on big screens, and the labels are centred in the buttons.
- Text in the game is sharper at every GUI scale: the menu fonts are drawn at the screen's own pixels, so strokes no longer vary in weight.

### Launcher 0.9.1

- Signing in no longer uses the proxy, the Wardrobe follows the chosen account, and accounts without a skin show the real default skin.

Needs the Horizon fork's new commit 047cff3 (a font option); the game is rebuilt on it.
