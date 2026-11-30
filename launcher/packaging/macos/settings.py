# dmgbuild's settings for the Mors installer window: Mors.app, an arrow, the Applications folder.
# dmgbuild writes the window's layout itself, so building opens no Finder window.
# `defines["app"]` is the Mors.app to put in (mors-release passes it).
import os.path

app = defines["app"]  # noqa: F821 (dmgbuild provides `defines`)
# dmgbuild runs this file with exec(), without __file__: the folder comes from the caller.
here = defines["here"]  # noqa: F821

format = "UDZO"
filesystem = "HFS+"
files = [app]
symlinks = {"Applications": "/Applications"}
icon = os.path.join(app, "Contents", "Resources", "Mors.icns")

background = os.path.join(here, "background.png")
window_rect = ((200, 160), (660, 408))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
arrange_by = None
icon_size = 128
text_size = 13
icon_locations = {os.path.basename(app): (170, 106), "Applications": (490, 106)}
