//! Kit overlay window for Seed ESP & Hunt: selectable tabs (`Structures`, `Biomes`, `Blocks`,
//! `Items`, `Books`, `Mobs`, `Hunt`), per-source filter chips on `Items` and `Books`, arbitrary
//! block selection + `By Seed` toggle on `Blocks`, and live structure/biome/book lists.

use super::books::BOOK_PREFIX;
use super::loot::chest_item;
use super::sources::{BookSource, BookSources, ItemSource, ItemSources};
use super::structures::{
    book_kinds, is_biome_kind, normalize, structure_kind, structure_label, shown_entries,
    Pin, SeedEspState, Tab, CHEST_ONLY_BOOKS, HUNTED, ITEM_PREFIX, OVERWORLD, NETHER, END,
    STRUCTURES,
};
use crate::kit::{
    self, bold, medium, Align, Argb, Ctx, Draw, Field, Look, Rect, Scroll, Ui, BG, DIM, ENTER,
    ESCAPE, GOOD, INK, S2, S3, SOFT,
};

type H<'a> = Ui<'a, Hit>;

const WIDTH: f32 = 680.0;
const HEIGHT: f32 = 520.0;
const CELL: f32 = 30.0;
const GAP: f32 = 4.0;
const ROW_H: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerTab {
    Esp(Tab),
    Hunt,
}

impl PickerTab {
    pub const ALL: [PickerTab; 7] = [
        PickerTab::Esp(Tab::Structures),
        PickerTab::Esp(Tab::Biomes),
        PickerTab::Esp(Tab::Blocks),
        PickerTab::Esp(Tab::Items),
        PickerTab::Esp(Tab::Books),
        PickerTab::Esp(Tab::Mobs),
        PickerTab::Hunt,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PickerTab::Esp(t) => t.label(),
            PickerTab::Hunt => "Hunt",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Shade,
    Pane,
    Close,
    Tab(usize),
    Search,
    OnlyChosen,
    ListToggle,
    BlocksBySeed,
    AddTypedBlock,
    ClearSearch,
    ItemSrcAll,
    ItemSrcNone,
    ItemSrc(usize),
    BookSrcAll,
    BookSrcNone,
    BookSrc(usize),
    Entry(usize),
    ListRow(usize),
    HuntEntry(usize),
    Unpin,
    StyleOrCount,
    Tracers,
    Labels,
    RangeOrGear,
    ClearTab,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EspAct {
    Close,
    Save,
    PlayClick,
    RefreshCatalogs,
    StateChanged,
}

#[derive(Debug)]
pub struct SeedEspPicker {
    pub tab: PickerTab,
    pub search: Field,
    pub only_chosen: bool,
    pub list_mode: [bool; 6],
    pub scroll: Scroll,
    pub tip: Option<(String, String)>,
    hits: Vec<(Rect, Hit)>,
    shown_ids: Vec<String>,
    list_snapshot: Vec<(Option<usize>, Option<[i32; 2]>, Option<usize>)>,
    hunt_entries: Vec<String>,
}

impl Default for SeedEspPicker {
    fn default() -> Self {
        Self::new()
    }
}

impl SeedEspPicker {
    pub fn new() -> Self {
        Self {
            tab: PickerTab::Esp(Tab::Structures),
            search: Field { focused: true, ..Field::default() },
            only_chosen: false,
            list_mode: [false; 6],
            scroll: Scroll { at: 0.0, content: 0.0 },
            tip: None,
            hits: Vec::new(),
            shown_ids: Vec::new(),
            list_snapshot: Vec::new(),
            hunt_entries: Vec::new(),
        }
    }

    pub fn frame(&mut self, cx: &Ctx<'_>, state: &SeedEspState) -> Vec<Draw> {
        let mut ui = H::new(cx);
        let screen = cx.size;
        let (w, h) = (WIDTH.min(screen[0] - 20.0), HEIGHT.min(screen[1] - 20.0));
        let (x, y) = (((screen[0] - w) / 2.0).round(), ((screen[1] - h) / 2.0).round());

        ui.shade(Hit::Shade);
        ui.rect([x, y, w, h], 16.0, BG);
        ui.rim([x, y, w, h], 16.0);
        ui.hit([x, y, w, h], Hit::Pane);

        // Header + status.
        ui.text([x + 20.0, y + 18.0], "Seed ESP & Hunt", bold(19), INK);
        let settings = state.settings_ref();
        let status = match state.seed {
            Some(seed) => format!(
                "Seed: {seed}  ·  Shown: {}  ·  Hunt: {}",
                settings.shown.0.len(),
                settings.hunted.0.len()
            ),
            None => format!(
                "Seed: unknown  ·  Shown: {}  ·  Hunt: {}",
                settings.shown.0.len(),
                settings.hunted.0.len()
            ),
        };
        let status_color = if state.seed.is_some() { GOOD } else { DIM };
        ui.line([x + 180.0, y + 18.0, w - 230.0, 22.0], &status, medium(13), status_color, Align::Right);

        let close = [x + w - 46.0, y + 14.0, 30.0, 30.0];
        if ui.hover(close) {
            ui.rect(close, 8.0, S3);
        }
        ui.icon_in(close, "x", 16.0, DIM);
        ui.hit(close, Hit::Close);

        // Tabs row.
        let tab_y = y + 48.0;
        let tab_w = ((w - 40.0 - 6.0 * 4.0) / 7.0).floor();
        for (i, t) in PickerTab::ALL.iter().enumerate() {
            let r = [x + 20.0 + i as f32 * (tab_w + 4.0), tab_y, tab_w, 26.0];
            let active = *t == self.tab;
            let look = if active { Look::Main } else { Look::Plain };
            ui.button(r, t.label(), None, look, Hit::Tab(i));
        }

        // Toolbar row (Search + Only chosen + tab-specific button).
        let bar_y = tab_y + 34.0;
        let right_btn_w = match self.tab {
            PickerTab::Esp(Tab::Blocks) => {
                if self.can_add_typed(&settings.shown.0, &settings.hunted.0).is_some() {
                    206.0
                } else {
                    118.0
                }
            }
            PickerTab::Esp(Tab::Structures | Tab::Biomes | Tab::Books) => 104.0,
            _ => 0.0,
        };
        let only_w = 104.0;
        let field_w = (w - 40.0 - only_w - if right_btn_w > 0.0 { right_btn_w + 6.0 } else { 0.0 } - 6.0).max(120.0);
        self.search.focused = true;
        ui.field([x + 20.0, bar_y, field_w, 30.0], Some("search"), &self.search, "Search...", Hit::Search);
        if !self.search.text.is_empty() {
            let clear = [x + 20.0 + field_w - 24.0, bar_y + 3.0, 22.0, 24.0];
            if ui.hover(clear) {
                ui.rect(clear, 6.0, S3);
            }
            ui.icon_in(clear, "x", 12.0, DIM);
            ui.hit(clear, Hit::ClearSearch);
        }
        let only_x = x + 20.0 + field_w + 6.0;
        ui.button(
            [only_x, bar_y, only_w, 30.0],
            if self.only_chosen { "Chosen: ON" } else { "Chosen: All" },
            None,
            if self.only_chosen { Look::Main } else { Look::Plain },
            Hit::OnlyChosen,
        );

        let extra_x = only_x + only_w + 6.0;
        match self.tab {
            PickerTab::Esp(Tab::Blocks) => {
                ui.button(
                    [extra_x, bar_y, 118.0, 30.0],
                    if settings.blocks_by_seed { "By Seed: ON" } else { "By Seed: OFF" },
                    None,
                    if settings.blocks_by_seed { Look::Main } else { Look::Plain },
                    Hit::BlocksBySeed,
                );
                if self.can_add_typed(&settings.shown.0, &settings.hunted.0).is_some() {
                    ui.button([extra_x + 124.0, bar_y, 82.0, 30.0], "+ Add ID", None, Look::Main, Hit::AddTypedBlock);
                }
            }
            PickerTab::Esp(t @ (Tab::Structures | Tab::Biomes | Tab::Books)) => {
                let on = self.list_mode[t.index()];
                ui.button(
                    [extra_x, bar_y, 104.0, 30.0],
                    if on { "List: ON" } else { "List: OFF" },
                    None,
                    if on { Look::Main } else { Look::Plain },
                    Hit::ListToggle,
                );
            }
            _ => {}
        }

        // Per-source "Search where" chip bars on Items and Books tabs.
        let mut content_top = bar_y + 36.0;
        if self.tab == PickerTab::Esp(Tab::Items) && !self.listing() {
            content_top = self.draw_item_sources(&mut ui, [x + 20.0, content_top, w - 40.0], &settings.item_sources) + 6.0;
        } else if self.tab == PickerTab::Esp(Tab::Books) && !self.listing() {
            content_top = self.draw_book_sources(&mut ui, [x + 20.0, content_top, w - 40.0], &settings.book_sources) + 6.0;
        }

        // Footer height & tip line height reserved at bottom.
        let footer_h = 34.0;
        let tip_h = 34.0;
        let footer_y = y + h - 14.0 - footer_h;
        let tip_y = footer_y - tip_h - 4.0;
        let area_h = (tip_y - content_top - 4.0).max(60.0);
        let area = [x + 20.0, content_top, w - 40.0, area_h];

        ui.rect(area, 10.0, S2);
        ui.clip(area);

        self.shown_ids.clear();
        self.list_snapshot.clear();
        self.hunt_entries.clear();
        let hovered_tip = match self.tab {
            PickerTab::Hunt => self.draw_hunt_view(&mut ui, area, state),
            PickerTab::Esp(t) if self.list_mode[t.index()] => self.draw_list_view(&mut ui, area, state, t),
            PickerTab::Esp(t) => self.draw_grid_view(&mut ui, area, state, t),
        };
        ui.unclip();
        if self.scroll.content > area[3] {
            ui.scrollbar([area[0] + area[2] - 5.0, area[1] + 4.0, 3.0, area[3] - 8.0], &self.scroll);
        }

        // Tip / Info bar.
        let tip_rect = [x + 20.0, tip_y, w - 40.0, tip_h];
        ui.rect(tip_rect, 8.0, S2);
        if let Some((head, sub)) = hovered_tip.as_ref().or(self.tip.as_ref()) {
            ui.line([tip_rect[0] + 10.0, tip_rect[1] + 2.0, tip_rect[2] - 20.0, 16.0], head, bold(12), INK, Align::Left);
            ui.line([tip_rect[0] + 10.0, tip_rect[1] + 16.0, tip_rect[2] - 20.0, 15.0], sub, medium(11), DIM, Align::Left);
        } else {
            let hint = match self.tab {
                PickerTab::Hunt => "Click any hunted entry to stop hunting it. Pin targets from Structures/Biomes/Books lists.",
                PickerTab::Esp(Tab::Blocks) => "Left-click: Show · Right-click: Hunt · Enable 'By Seed' or type any block ID + Add.",
                PickerTab::Esp(Tab::Items) => "Choose WHERE to search above, then Left-click to Show or Right-click to Hunt items.",
                PickerTab::Esp(Tab::Books) => "Choose Librarians and/or Structure chests above; Left-click: Show · Right-click: Hunt.",
                _ => "Left-click: Show through walls · Right-click: Hunt (compass + tracer + beam).",
            };
            ui.line([tip_rect[0] + 10.0, tip_rect[1], tip_rect[2] - 20.0, tip_h], hint, medium(12), DIM, Align::Left);
        }

        // Footer buttons.
        self.draw_footer(&mut ui, [x + 20.0, footer_y, w - 40.0, footer_h], &settings);

        self.hits = ui.hits;
        ui.draws
    }

    fn draw_item_sources(&self, ui: &mut H<'_>, area: [f32; 3], sources: &ItemSources) -> f32 {
        let [x0, mut y, max_w] = area;
        let label_w = ui.width("Where:", medium(11)) + 8.0;
        ui.text([x0, y + 3.0], "Where:", medium(11), DIM);
        let mut cx = x0 + label_w;
        let chip_h = 18.0;
        let row_gap = 3.0;

        let mut place = |text: &str, active: bool, hit: Hit| {
            let cw = ui.width(text, medium(11)) + 12.0;
            if cx + cw > x0 + max_w && cx > x0 + 4.0 {
                cx = x0;
                y += chip_h + row_gap;
            }
            let r = [cx, y, cw, chip_h];
            let hover = ui.hover(r);
            let bg: Argb = if active {
                ui.cx.accent
            } else if hover {
                S3
            } else {
                S2
            };
            ui.rect(r, 6.0, bg);
            ui.line(r, text, medium(11), if active { BG } else { SOFT }, Align::Middle);
            ui.hit(r, hit);
            cx += cw + 3.0;
        };

        let all_on = sources.0.len() == ItemSource::ALL.len();
        place("All", all_on, Hit::ItemSrcAll);
        place("None", sources.0.is_empty(), Hit::ItemSrcNone);
        for (i, src) in ItemSource::ALL.iter().enumerate() {
            place(src.label(), sources.contains(*src), Hit::ItemSrc(i));
        }
        y + chip_h
    }

    fn draw_book_sources(&self, ui: &mut H<'_>, area: [f32; 3], sources: &BookSources) -> f32 {
        let [x0, mut y, max_w] = area;
        let label_w = ui.width("Where:", medium(11)) + 8.0;
        ui.text([x0, y + 3.0], "Where:", medium(11), DIM);
        let mut cx = x0 + label_w;
        let chip_h = 18.0;
        let row_gap = 3.0;

        let mut place = |text: &str, active: bool, hit: Hit| {
            let cw = ui.width(text, medium(11)) + 12.0;
            if cx + cw > x0 + max_w && cx > x0 + 4.0 {
                cx = x0;
                y += chip_h + row_gap;
            }
            let r = [cx, y, cw, chip_h];
            let hover = ui.hover(r);
            let bg: Argb = if active {
                ui.cx.accent
            } else if hover {
                S3
            } else {
                S2
            };
            ui.rect(r, 6.0, bg);
            ui.line(r, text, medium(11), if active { BG } else { SOFT }, Align::Middle);
            ui.hit(r, hit);
            cx += cw + 3.0;
        };

        let all_on = sources.0.len() == BookSource::ALL.len();
        place("All", all_on, Hit::BookSrcAll);
        place("None", sources.0.is_empty(), Hit::BookSrcNone);
        for (i, src) in BookSource::ALL.iter().enumerate() {
            place(src.label(), sources.contains(*src), Hit::BookSrc(i));
        }
        y + chip_h
    }

    fn draw_grid_view(
        &mut self,
        ui: &mut H<'_>,
        area: Rect,
        state: &SeedEspState,
        tab: Tab,
    ) -> Option<(String, String)> {
        let settings = state.settings_ref();
        let catalog = &state.catalogs[tab.index()];
        let shown = shown_entries(catalog, &settings, &self.search.text, self.only_chosen);
        let cols = (((area[2] - 16.0 + GAP) / (CELL + GAP)).floor() as usize).max(4);
        let rows = shown.len().div_ceil(cols);
        let content_h = rows as f32 * (CELL + GAP) + 8.0;
        let top = area[1] + 6.0 + self.scroll.lay(content_h, area[3]);

        if shown.is_empty() {
            let msg = if catalog.is_empty() {
                "Join a world to populate catalogs."
            } else {
                "No matching entries."
            };
            ui.line(area, msg, medium(13), DIM, Align::Middle);
            return None;
        }

        let mut hovered_tip = None;
        for (idx, &cat_idx) in shown.iter().enumerate() {
            let e = &catalog[cat_idx];
            let col = idx % cols;
            let row = idx / cols;
            let r = [
                area[0] + 6.0 + col as f32 * (CELL + GAP),
                top + row as f32 * (CELL + GAP),
                CELL,
                CELL,
            ];
            if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                continue;
            }
            let local_i = self.shown_ids.len();
            self.shown_ids.push(e.id.clone());

            let is_shown = settings.shown.0.contains(&e.id);
            let is_hunted = settings.hunted.0.contains(&e.id);
            let hover = ui.hover(r);

            if is_hunted {
                ui.rect(r, 6.0, HUNTED);
            } else if hover {
                ui.rect(r, 6.0, S3);
            }
            let inner = [r[0] + 2.0, r[1] + 2.0, r[2] - 4.0, r[3] - 4.0];
            let fill = if is_shown { 0xFF235D2B } else { 0xFF15171D };
            ui.rect(inner, 4.0, fill);
            if hover {
                ui.rect(inner, 4.0, 0x35FFFFFF);
            }
            if let Some(skin) = &e.face {
                ui.draws.push(Draw::Head { who: skin.clone(), at: [inner[0] + 5.0, inner[1] + 5.0], size: 16.0 });
            } else if !e.icon.is_empty() {
                ui.draws.push(Draw::Stack { id: e.icon.clone(), at: [inner[0] + 5.0, inner[1] + 5.0], size: 16.0 });
            } else {
                let abbr: String = e.name.chars().take(2).collect();
                ui.line(inner, &abbr, bold(10), INK, Align::Middle);
            }
            ui.hit(r, Hit::Entry(local_i));

            if hover {
                let kind = structure_kind(&e.id);
                let sub = if let Some(k) = kind {
                    let dim = match STRUCTURES[k].dimension {
                        OVERWORLD => "Overworld",
                        NETHER => "Nether",
                        END => "End",
                        d => d,
                    };
                    format!("{dim} · LMB: Show ({}) · RMB: Hunt ({})", on_off(is_shown), on_off(is_hunted))
                } else if let Some(book_id) = e.id.strip_prefix(BOOK_PREFIX) {
                    let places: Vec<String> = [OVERWORLD, NETHER]
                        .into_iter()
                        .flat_map(|d| book_kinds([book_id], d))
                        .map(|k| structure_label(STRUCTURES[k].key))
                        .collect();
                    let chest_note = if places.is_empty() {
                        "No chest tables".to_owned()
                    } else if places.len() > 3 {
                        format!("{} structures", places.len())
                    } else {
                        places.join(", ")
                    };
                    let lib = if CHEST_ONLY_BOOKS.contains(&book_id) { "Chest only" } else { "Librarians + Chests" };
                    format!("{lib} · {chest_note} · LMB: Show · RMB: Hunt")
                } else if let Some(item_id) = e.id.strip_prefix(ITEM_PREFIX) {
                    let src_note = if chest_item(item_id).is_some() {
                        "Loot chests + ground (filtered by Where)"
                    } else {
                        "Ground drops"
                    };
                    format!("{src_note} · LMB: Show · RMB: Hunt")
                } else {
                    format!("{} · LMB: Show ({}) · RMB: Hunt ({})", e.id, on_off(is_shown), on_off(is_hunted))
                };
                hovered_tip = Some((e.name.clone(), sub));
            }
        }
        hovered_tip
    }

    fn draw_list_view(
        &mut self,
        ui: &mut H<'_>,
        area: Rect,
        state: &SeedEspState,
        tab: Tab,
    ) -> Option<(String, String)> {
        let rows = &state.list_rows[tab.index()];
        let content_h = rows.len() as f32 * ROW_H + 8.0;
        let top = area[1] + 4.0 + self.scroll.lay(content_h, area[3]);

        if rows.is_empty() {
            let msg = if state.seed.is_none() {
                "World seed unknown yet — waiting for Seed Cracker or manual entry."
            } else {
                "No locations computed yet — choose entries and enable Seed ESP / Hunt."
            };
            ui.line(area, msg, medium(13), DIM, Align::Middle);
            return None;
        }

        let mut hovered_tip = None;
        let query = self.search.text.trim().to_lowercase();
        let mut vis_row = 0usize;
        for row in rows {
            if !query.is_empty() && !row.text.to_lowercase().contains(&query) {
                continue;
            }
            let r = [area[0] + 6.0, top + vis_row as f32 * ROW_H, area[2] - 18.0, ROW_H - 2.0];
            vis_row += 1;
            if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                continue;
            }
            let is_pinned = row.kind.zip(row.chunk).is_some_and(|(kind, chunk)| state.pin == Some(Pin { kind, chunk }));
            let hover = ui.hover(r);
            if is_pinned {
                ui.rect(r, 6.0, 0xFF4A3D12);
            } else if hover {
                ui.rect(r, 6.0, S3);
            }
            let swatch = [r[0] + 6.0, r[1] + 7.0, 8.0, 8.0];
            ui.rect(swatch, 2.0, row.color | 0xFF00_0000);
            ui.line([r[0] + 20.0, r[1], r[2] - 24.0, r[3]], &row.text, medium(12), row.color | 0xFF00_0000, Align::Left);

            if row.kind.is_some() || row.stream_level.is_some() {
                let idx = self.list_snapshot.len();
                self.list_snapshot.push((row.kind, row.chunk, row.stream_level));
                ui.hit(r, Hit::ListRow(idx));
            }
            if hover {
                let hint = if is_pinned {
                    "Click to unpin compass target."
                } else if row.kind.is_some() {
                    "Click to pin as compass target."
                } else if row.stream_level.is_some() {
                    "Click to reset stream offset prediction."
                } else {
                    ""
                };
                if !hint.is_empty() {
                    hovered_tip = Some((row.text.clone(), hint.to_owned()));
                }
            }
        }
        hovered_tip
    }

    fn draw_hunt_view(&mut self, ui: &mut H<'_>, area: Rect, state: &SeedEspState) -> Option<(String, String)> {
        let settings = state.settings_ref();
        let query = self.search.text.trim().to_lowercase();
        let entries: Vec<String> = settings
            .hunted
            .0
            .iter()
            .filter(|e| query.is_empty() || e.contains(&query))
            .cloned()
            .collect();
        let total_rows = entries.len() + usize::from(state.pin.is_some()) + state.targets.len().min(10) + 2;
        let content_h = total_rows as f32 * ROW_H + 16.0;
        let mut y = area[1] + 6.0 + self.scroll.lay(content_h, area[3]);

        let mut hovered_tip = None;
        if let Some(pin) = state.pin {
            let label = format!("Pinned compass target: {}  ({:?})", structure_label(STRUCTURES[pin.kind].key), pin.chunk);
            let r = [area[0] + 8.0, y, area[2] - 20.0, ROW_H - 2.0];
            let hover = ui.hover(r);
            ui.rect(r, 6.0, if hover { S3 } else { 0xFF4A3D12 });
            ui.line([r[0] + 8.0, r[1], r[2] - 16.0, r[3]], &label, bold(12), HUNTED, Align::Left);
            ui.hit(r, Hit::Unpin);
            if hover {
                hovered_tip = Some((label, "Click to clear pinned target.".to_owned()));
            }
            y += ROW_H + 4.0;
        }

        ui.text([area[0] + 10.0, y + 4.0], &format!("Hunted entries ({}) — click to remove:", entries.len()), bold(12), SOFT);
        y += ROW_H;

        for e in entries {
            let r = [area[0] + 8.0, y, area[2] - 20.0, ROW_H - 2.0];
            y += ROW_H;
            if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                continue;
            }
            let hover = ui.hover(r);
            if hover {
                ui.rect(r, 6.0, S3);
                hovered_tip = Some((e.clone(), "Click to remove from Hunt list.".to_owned()));
            }
            let idx = self.hunt_entries.len();
            self.hunt_entries.push(e.clone());
            ui.line([r[0] + 8.0, r[1], r[2] - 16.0, r[3]], &e, medium(12), HUNTED, Align::Left);
            ui.hit(r, Hit::HuntEntry(idx));
        }

        if !state.targets.is_empty() {
            y += 6.0;
            ui.text([area[0] + 10.0, y + 4.0], &format!("Active nearest targets ({}):", state.targets.len()), bold(12), GOOD);
            y += ROW_H;
            for t in state.targets.iter().take(10) {
                let r = [area[0] + 8.0, y, area[2] - 20.0, ROW_H - 2.0];
                y += ROW_H;
                if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                    continue;
                }
                let txt = format!("{}  ({:.0} m at {:.0}, {:.0}, {:.0})", t.label, t.distance, t.at[0], t.at[1], t.at[2]);
                ui.line([r[0] + 8.0, r[1], r[2] - 16.0, r[3]], &txt, medium(12), INK, Align::Left);
            }
        }
        hovered_tip
    }

    fn draw_footer(&self, ui: &mut H<'_>, area: Rect, settings: &super::structures::Settings) {
        let [x, y, w, h] = area;
        let btn_w = ((w - 5.0 * 6.0) / 6.0).floor();
        let tab = match self.tab {
            PickerTab::Esp(t) => t,
            PickerTab::Hunt => Tab::Structures,
        };
        let look = settings.look(tab);

        let b0 = if settings.counts(tab) {
            format!("Count: {}", settings.count)
        } else {
            format!("Style: {}", look.style.label(tab))
        };
        let b1 = format!("Tracers: {}", on_off(look.tracers));
        let b2 = format!("Labels: {}", on_off(look.labels));
        let b3 = match tab {
            Tab::Mobs => format!("Gear: {}", on_off(settings.gear)),
            Tab::Blocks | Tab::Items => format!("Range: {} ch", settings.range),
            Tab::Structures | Tab::Biomes | Tab::Books => format!("Count: {}", settings.count),
        };

        let labels = [b0.as_str(), b1.as_str(), b2.as_str(), b3.as_str(), "Clear Tab", "Done"];
        let hits = [Hit::StyleOrCount, Hit::Tracers, Hit::Labels, Hit::RangeOrGear, Hit::ClearTab, Hit::Close];
        for i in 0..6 {
            let r = [x + i as f32 * (btn_w + 6.0), y, btn_w, h];
            let l = if i == 4 { Look::Bad } else if i == 5 { Look::Main } else { Look::Plain };
            ui.button(r, labels[i], None, l, hits[i]);
        }
    }

    fn listing(&self) -> bool {
        match self.tab {
            PickerTab::Esp(t) => self.list_mode[t.index()],
            PickerTab::Hunt => false,
        }
    }

    fn can_add_typed(&self, shown: &std::collections::BTreeSet<String>, hunted: &std::collections::BTreeSet<String>) -> Option<String> {
        let raw = self.search.text.trim();
        if raw.is_empty() {
            return None;
        }
        let id = normalize(&format!("{}{}", super::structures::BLOCK_PREFIX, raw.strip_prefix("block:").unwrap_or(raw)))?;
        if shown.contains(&id) || hunted.contains(&id) {
            return None;
        }
        Some(id)
    }

    pub fn press(&mut self, at: [f32; 2], button: u8, state: &mut SeedEspState) -> Vec<EspAct> {
        let Some((_, hit)) = kit::at(&self.hits, at) else {
            return vec![EspAct::Close];
        };
        if button == 0 {
            if let Hit::Tab(i) = hit {
                if let Some(t) = PickerTab::ALL.get(i).copied() {
                    self.tab = t;
                    self.scroll.at = 0.0;
                    return vec![EspAct::PlayClick];
                }
            }
        }
        match hit {
            Hit::Shade | Hit::Close => vec![EspAct::Close],
            Hit::Pane | Hit::Search => Vec::new(),
            Hit::ClearSearch => {
                self.search.text.clear();
                self.search.all = false;
                self.scroll.at = 0.0;
                vec![EspAct::PlayClick]
            }
            Hit::OnlyChosen => {
                self.only_chosen = !self.only_chosen;
                self.scroll.at = 0.0;
                vec![EspAct::PlayClick]
            }
            Hit::ListToggle => {
                if let PickerTab::Esp(t) = self.tab {
                    self.list_mode[t.index()] = !self.list_mode[t.index()];
                    self.scroll.at = 0.0;
                    return vec![EspAct::PlayClick];
                }
                Vec::new()
            }
            Hit::BlocksBySeed => {
                state.change(|s| s.blocks_by_seed = !s.blocks_by_seed);
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::AddTypedBlock => {
                let s = state.settings_ref();
                if let Some(id) = self.can_add_typed(&s.shown.0, &s.hunted.0) {
                    state.change(|cfg| {
                        cfg.shown.0.insert(id.clone());
                    });
                    self.tip = Some((format!("Added {id}"), "Enabled for Seed & Chunk Block ESP.".to_owned()));
                    return vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged];
                }
                Vec::new()
            }
            Hit::ItemSrcAll => {
                state.change(|s| s.item_sources = ItemSources::all());
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::ItemSrcNone => {
                state.change(|s| s.item_sources = ItemSources::none());
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::ItemSrc(i) => {
                if let Some(src) = ItemSource::ALL.get(i).copied() {
                    state.change(|s| {
                        s.item_sources.toggle(src);
                    });
                    return vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged];
                }
                Vec::new()
            }
            Hit::BookSrcAll => {
                state.change(|s| {
                    s.book_sources = BookSources::all();
                    s.librarians = true;
                });
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::BookSrcNone => {
                state.change(|s| {
                    s.book_sources = BookSources::none();
                    s.librarians = false;
                });
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::BookSrc(i) => {
                if let Some(src) = BookSource::ALL.get(i).copied() {
                    state.change(|s| {
                        s.book_sources.toggle(src);
                        s.librarians = s.book_sources.allows_librarians();
                    });
                    return vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged];
                }
                Vec::new()
            }
            Hit::Entry(i) => {
                let Some(id) = self.shown_ids.get(i).cloned() else {
                    return Vec::new();
                };
                if button == 1 {
                    state.change(|s| {
                        s.hunted.toggle(&id);
                    });
                    state.hunt.forget();
                    return vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged];
                }
                if button == 0 {
                    state.change(|s| {
                        s.shown.toggle(&id);
                    });
                    return vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged];
                }
                Vec::new()
            }
            Hit::ListRow(i) => {
                let Some((kind, chunk, level)) = self.list_snapshot.get(i).copied() else {
                    return Vec::new();
                };
                if let (Some(kind), Some(chunk)) = (kind, chunk) {
                    let pin = Pin { kind, chunk };
                    state.pin = if state.pin == Some(pin) { None } else { Some(pin) };
                    return vec![EspAct::PlayClick, EspAct::StateChanged];
                }
                if let Some(lvl) = level {
                    if let Some(st) = state.books.streams.get_mut(lvl) {
                        st.forget();
                        state.books.dirty = true;
                        return vec![EspAct::PlayClick, EspAct::StateChanged];
                    }
                }
                Vec::new()
            }
            Hit::HuntEntry(i) => {
                if let Some(id) = self.hunt_entries.get(i).cloned() {
                    state.change(|s| {
                        s.hunted.0.remove(&id);
                    });
                    state.hunt.forget();
                    return vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged];
                }
                Vec::new()
            }
            Hit::Unpin => {
                state.pin = None;
                vec![EspAct::PlayClick, EspAct::StateChanged]
            }
            Hit::StyleOrCount => {
                let tab = match self.tab {
                    PickerTab::Esp(t) => t,
                    PickerTab::Hunt => Tab::Structures,
                };
                state.change(|s| {
                    if s.counts(tab) {
                        s.count = s.next_count();
                    } else {
                        let next = s.look(tab).style.next();
                        s.look_mut(tab).style = next;
                    }
                });
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::Tracers => {
                let tab = match self.tab {
                    PickerTab::Esp(t) => t,
                    PickerTab::Hunt => Tab::Structures,
                };
                state.change(|s| {
                    let l = s.look_mut(tab);
                    l.tracers = !l.tracers;
                });
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::Labels => {
                let tab = match self.tab {
                    PickerTab::Esp(t) => t,
                    PickerTab::Hunt => Tab::Structures,
                };
                state.change(|s| {
                    let l = s.look_mut(tab);
                    l.labels = !l.labels;
                });
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::RangeOrGear => {
                let tab = match self.tab {
                    PickerTab::Esp(t) => t,
                    PickerTab::Hunt => Tab::Structures,
                };
                state.change(|s| match tab {
                    Tab::Mobs => s.gear = !s.gear,
                    Tab::Blocks | Tab::Items => s.range = s.next_range(),
                    Tab::Structures | Tab::Biomes | Tab::Books => s.count = s.next_count(),
                });
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::ClearTab => {
                match self.tab {
                    PickerTab::Hunt => {
                        state.change(|s| s.hunted.0.clear());
                        state.hunt.forget();
                    }
                    PickerTab::Esp(t) => {
                        state.change(|s| {
                            s.shown.clear(t);
                            s.hunted.clear(t);
                        });
                        if let Some(p) = state.pin {
                            if (t == Tab::Biomes && is_biome_kind(p.kind))
                                || (t == Tab::Structures && !is_biome_kind(p.kind))
                            {
                                state.pin = None;
                            }
                        }
                    }
                }
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::Tab(_) => Vec::new(),
        }
    }

    pub fn scroll(&mut self, notches: f32) {
        self.scroll.wheel(notches * 1.5);
    }

    pub fn key(&mut self, key: &str, command: bool, state: &mut SeedEspState) -> Vec<EspAct> {
        if key == ESCAPE {
            return vec![EspAct::Close];
        }
        if key == ENTER && self.tab == PickerTab::Esp(Tab::Blocks) {
            let s = state.settings_ref();
            if let Some(id) = self.can_add_typed(&s.shown.0, &s.hunted.0) {
                state.change(|cfg| {
                    cfg.shown.0.insert(id.clone());
                });
                self.tip = Some((format!("Added {id}"), "Enabled for Seed & Chunk Block ESP.".to_owned()));
                return vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged];
            }
        }
        if key == "key.keyboard.a" && command {
            self.search.select_all();
            return Vec::new();
        }
        self.search.key(key);
        self.scroll.at = 0.0;
        Vec::new()
    }

    pub fn char(&mut self, c: char) {
        if self.search.text.chars().count() < 48 {
            self.search.char(c);
            self.scroll.at = 0.0;
        }
    }

    pub fn paste(&mut self, text: &str) {
        self.search.paste(&text.chars().take(48).collect::<String>());
        self.scroll.at = 0.0;
    }
}

fn on_off(b: bool) -> &'static str {
    if b { "ON" } else { "OFF" }
}
