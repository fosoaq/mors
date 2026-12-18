//! Redesigned Kit overlay window for Seed ESP & Hunt:
//! - Spacious two-column layout (content browser on the left, sticky Inspector + Tab Settings sidebar on the right)
//! - Large 38px icons in 62px tiles for Blocks/Items/Mobs, named 2-column cards for Structures/Biomes/Loot Books/Players
//! - Zero-flicker hover: flush hit cells + sticky Inspector preview + static bottom keybind legend
//! - Clear block scan radius in blocks and chunks (64–384 blocks / 4–24 chunks)
//! - Structure loot chest books only (librarian trade rolling lives in Villager Roller)

use super::books::BOOK_PREFIX;
use super::loot::chest_item;
use super::sources::{BookSource, BookSources, ItemSource, ItemSources};
use super::structures::{
    CHEST_ONLY_BOOKS, COUNTS, END, Entry, HUNTED, ITEM_PREFIX, NETHER, OVERWORLD, PLAYER_PREFIX, Pin, RANGES,
    STRUCTURES, SeedEspState, Tab, book_kinds, is_biome_kind, normalize, shown_entries, structure_kind,
    structure_label,
};
use crate::kit::{
    self, Align, Argb, Ctx, DIM, Draw, ENTER, ESCAPE, FAINT, Field, GOOD, INK, Look, ON_ACCENT, Rect, S1, S2, S3, S4,
    SOFT, Scroll, Ui, bold, fade, medium,
};

type H<'a> = Ui<'a, Hit>;

const WIDTH: f32 = 1040.0;
const HEIGHT: f32 = 760.0;
const PAD: f32 = 22.0;
const SIDE_W: f32 = 284.0;
const COL_GAP: f32 = 14.0;

// Grid & card dimensions (design pixels on a 1920x1080 canvas)
const TILE: f32 = 62.0;
const TILE_GAP: f32 = 6.0;
const TILE_ICON: f32 = 38.0;
const CARD_H: f32 = 54.0;
const CARD_GAP: f32 = 8.0;
const LIST_ROW_H: f32 = 48.0;

const ESP_GREEN: Argb = 0xFF4A_DE80;
const ESP_BG: Argb = 0xFF17_3825;
const ESP_BG_HOVER: Argb = 0xFF1F_4A31;
const HUNT_BG: Argb = 0xFF3A_2E12;
const PANEL_BG: Argb = 0xF50E_0F13;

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

#[derive(Clone, Debug, PartialEq, Eq)]
struct Inspected {
    id: String,
    name: String,
    icon: String,
    face: Option<String>,
    detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Shade,
    Pane,
    Close,
    CopySeed,
    Tab(usize),
    Search,
    ClearSearch,
    FilterAll,
    FilterChosen,
    ViewCatalog,
    ViewFound,
    ToggleSources,
    AddTypedBlock,
    BlocksBySeed,
    ItemSrcAll,
    ItemSrcNone,
    ItemSrcGround,
    ItemSrcStructures,
    ItemSrc(usize),
    BookSrcAll,
    BookSrcNone,
    BookSrc(usize),
    Entry(usize),
    InspectToggleEsp,
    InspectToggleHunt,
    ListRow(usize),
    HuntEntry(usize),
    Unpin,
    Style,
    Tracers,
    Labels,
    Gear,
    RangeDec,
    RangeInc,
    CountDec,
    CountInc,
    ClearTab,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EspAct {
    Close,
    Save,
    PlayClick,
    RefreshCatalogs,
    StateChanged,
    CopySeed(i64),
}

#[derive(Debug)]
pub struct SeedEspPicker {
    pub tab: PickerTab,
    pub search: Field,
    pub only_chosen: bool,
    pub list_mode: [bool; 6],
    pub sources_open: bool,
    pub scroll: Scroll,
    inspected: Option<Inspected>,
    status_flash: Option<(String, u64)>,
    hits: Vec<(Rect, Hit)>,
    shown_ids: Vec<String>,
    list_snapshot: Vec<(Option<usize>, Option<[i32; 2]>)>,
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
            sources_open: false,
            scroll: Scroll::default(),
            inspected: None,
            status_flash: None,
            hits: Vec::new(),
            shown_ids: Vec::new(),
            list_snapshot: Vec::new(),
            hunt_entries: Vec::new(),
        }
    }

    pub fn frame(&mut self, cx: &Ctx<'_>, state: &SeedEspState) -> Vec<Draw> {
        let mut ui = H::new(cx);
        let screen = cx.size;
        let w = WIDTH.min((screen[0] - 32.0).max(760.0));
        let h = HEIGHT.min((screen[1] - 32.0).max(520.0));
        let x = ((screen[0] - w) / 2.0).round();
        let y = ((screen[1] - h) / 2.0).round();

        ui.shade(Hit::Shade);
        ui.rect([x, y, w, h], 18.0, PANEL_BG);
        ui.rim([x, y, w, h], 18.0);
        ui.hit([x, y, w, h], Hit::Pane);

        let settings = state.settings_ref();

        // 1. Header bar
        self.draw_header(&mut ui, [x + PAD, y + 16.0, w - 2.0 * PAD, 36.0], state, &settings, cx.now_ms);

        // 2. Navigation tab bar
        let tabs_y = y + 60.0;
        self.draw_tabs(&mut ui, [x + PAD, tabs_y, w - 2.0 * PAD, 36.0], &settings);

        // 3. Footer legend bar (static — never flickers!)
        let legend_h = 28.0;
        let legend_y = y + h - 12.0 - legend_h;
        self.draw_legend(&mut ui, [x + PAD, legend_y, w - 2.0 * PAD, legend_h]);

        // 4. Body split: Left main browser + Right Inspector & Settings sidebar
        let body_y = tabs_y + 46.0;
        let body_h = (legend_y - body_y - 10.0).max(200.0);
        let side_w = SIDE_W.min((w * 0.31).max(250.0));
        let main_w = (w - 2.0 * PAD - side_w - COL_GAP).max(360.0);
        let main_rect = [x + PAD, body_y, main_w, body_h];
        let side_rect = [x + PAD + main_w + COL_GAP, body_y, side_w, body_h];

        // 5. Left column: toolbar + optional collapsible source filter + scrollable content
        let mut content_y =
            self.draw_toolbar(&mut ui, [main_rect[0], main_rect[1], main_rect[2], 36.0], state, &settings);

        if !self.listing() {
            if self.tab == PickerTab::Esp(Tab::Items) {
                content_y = self.draw_item_sources_bar(
                    &mut ui,
                    [main_rect[0], content_y + 8.0, main_rect[2]],
                    &settings.item_sources,
                );
            } else if self.tab == PickerTab::Esp(Tab::Books) {
                content_y = self.draw_book_sources_bar(
                    &mut ui,
                    [main_rect[0], content_y + 8.0, main_rect[2]],
                    &settings.book_sources,
                );
            }
        }

        let area_y = content_y + 10.0;
        let area_h = (main_rect[1] + main_rect[3] - area_y).max(100.0);
        let area = [main_rect[0], area_y, main_rect[2], area_h];

        ui.rect(area, 12.0, S1);
        ui.rim(area, 12.0);
        ui.clip(area);

        self.shown_ids.clear();
        self.list_snapshot.clear();
        self.hunt_entries.clear();

        let hovered = match self.tab {
            PickerTab::Hunt => {
                self.draw_hunt_view(&mut ui, area, state, &settings);
                None
            }
            PickerTab::Esp(t) if self.list_mode[t.index()] => {
                self.draw_found_list(&mut ui, area, state, t);
                None
            }
            PickerTab::Esp(t @ (Tab::Structures | Tab::Biomes | Tab::Books)) => {
                self.draw_card_grid(&mut ui, area, state, &settings, t)
            }
            PickerTab::Esp(Tab::Mobs) => self.draw_mobs_view(&mut ui, area, state, &settings),
            PickerTab::Esp(t @ (Tab::Blocks | Tab::Items)) => self.draw_tile_grid(&mut ui, area, state, &settings, t),
        };

        ui.unclip();
        if self.scroll.content > area[3] + 0.5 {
            ui.scrollbar([area[0] + area[2] - 7.0, area[1] + 6.0, 4.0, area[3] - 12.0], &self.scroll);
        }

        // Update sticky inspected item only when actively hovering an entry (never reset on gaps!)
        if let Some(item) = hovered {
            self.inspected = Some(item);
        }

        // 6. Right column: Inspector + Tab Settings + Actions
        self.draw_sidebar(&mut ui, side_rect, &settings);

        self.hits = ui.hits;
        ui.draws
    }

    fn draw_header(
        &self,
        ui: &mut H<'_>,
        r: Rect,
        state: &SeedEspState,
        settings: &super::structures::Settings,
        now_ms: u64,
    ) {
        let [x, y, w, h] = r;
        ui.line([x, y, 220.0, h], "Seed ESP & Hunt", bold(20), INK, Align::Left);

        let close = [x + w - 32.0, y + 2.0, 32.0, 32.0];
        if ui.hover(close) {
            ui.rect(close, 8.0, S3);
        }
        ui.icon_in(close, "x", 16.0, DIM);
        ui.hit(close, Hit::Close);

        // Right-aligned status pills placed from right to left so nothing ever collides
        let mut rx = close[0] - 10.0;

        let hunt_n = settings.hunted.0.len();
        let hunt_txt = format!("{hunt_n} Hunt");
        let hunt_w = (ui.width(&hunt_txt, medium(12)) + 26.0).round();
        rx -= hunt_w;
        let hr = [rx, y + 5.0, hunt_w, 26.0];
        ui.rect(hr, 8.0, if hunt_n > 0 { HUNT_BG } else { S2 });
        ui.rect([hr[0] + 9.0, hr[1] + 10.0, 6.0, 6.0], 3.0, if hunt_n > 0 { HUNTED } else { FAINT });
        ui.line(
            [hr[0] + 19.0, hr[1], hr[2] - 24.0, hr[3]],
            &hunt_txt,
            medium(12),
            if hunt_n > 0 { HUNTED } else { DIM },
            Align::Left,
        );

        rx -= 8.0;
        let esp_n = settings.shown.0.len();
        let esp_txt = format!("{esp_n} ESP");
        let esp_w = (ui.width(&esp_txt, medium(12)) + 26.0).round();
        rx -= esp_w;
        let er = [rx, y + 5.0, esp_w, 26.0];
        ui.rect(er, 8.0, if esp_n > 0 { ESP_BG } else { S2 });
        ui.rect([er[0] + 9.0, er[1] + 10.0, 6.0, 6.0], 3.0, if esp_n > 0 { ESP_GREEN } else { FAINT });
        ui.line(
            [er[0] + 19.0, er[1], er[2] - 24.0, er[3]],
            &esp_txt,
            medium(12),
            if esp_n > 0 { ESP_GREEN } else { DIM },
            Align::Left,
        );

        rx -= 8.0;
        let copied = self.status_flash.as_ref().is_some_and(|(_, until)| now_ms < *until);
        let seed_txt = if copied {
            self.status_flash.as_ref().map_or("Copied!".to_owned(), |(m, _)| m.clone())
        } else {
            match state.seed {
                Some(s) => format!("Seed: {s}"),
                None => "Seed: unknown".to_owned(),
            }
        };
        let seed_max = (rx - (x + 210.0)).max(120.0);
        let seed_w = (ui.width(&seed_txt, medium(12)) + 28.0).min(seed_max).round();
        rx -= seed_w;
        let sr = [rx, y + 5.0, seed_w, 26.0];
        let seed_hover = state.seed.is_some() && ui.hover(sr);
        ui.rect(sr, 8.0, if seed_hover { S3 } else { S2 });
        let dot_col = if state.seed.is_some() { GOOD } else { FAINT };
        ui.rect([sr[0] + 9.0, sr[1] + 10.0, 6.0, 6.0], 3.0, dot_col);
        ui.line(
            [sr[0] + 19.0, sr[1], sr[2] - 25.0, sr[3]],
            &seed_txt,
            medium(12),
            if state.seed.is_some() { INK } else { DIM },
            Align::Left,
        );
        if state.seed.is_some() {
            ui.hit(sr, Hit::CopySeed);
        }
    }

    fn draw_tabs(&self, ui: &mut H<'_>, r: Rect, settings: &super::structures::Settings) {
        let [x, y, w, h] = r;
        ui.rect(r, 10.0, S1);
        let pad = 3.0;
        let n = PickerTab::ALL.len();
        let gap = 3.0;
        let tab_w = (w - 2.0 * pad - gap * (n - 1) as f32) / n as f32;

        for (i, t) in PickerTab::ALL.iter().enumerate() {
            let tr = [x + pad + i as f32 * (tab_w + gap), y + pad, tab_w, h - 2.0 * pad];
            let active = *t == self.tab;
            let over = ui.hover(tr);
            let is_hunt = *t == PickerTab::Hunt;

            if active {
                ui.rect(tr, 7.0, if is_hunt { HUNT_BG } else { S3 });
                let bar_col = if is_hunt { HUNTED } else { ui.cx.accent };
                ui.rect([tr[0] + 14.0, tr[1] + tr[3] - 2.5, tr[2] - 28.0, 2.5], 1.25, bar_col);
            } else if over {
                ui.rect(tr, 7.0, S2);
            }

            let count = tab_active_count(*t, settings);
            let label = if count > 0 { format!("{} ({count})", t.label()) } else { t.label().to_owned() };
            let font = if active { bold(13) } else { medium(13) };
            let ink = if active {
                if is_hunt { HUNTED } else { INK }
            } else if over {
                INK
            } else if is_hunt && count > 0 {
                HUNTED
            } else {
                DIM
            };
            ui.line([tr[0] + 6.0, tr[1], tr[2] - 12.0, tr[3] - 1.0], &label, font, ink, Align::Middle);
            ui.hit(tr, Hit::Tab(i));
        }
    }

    fn draw_toolbar(
        &mut self,
        ui: &mut H<'_>,
        r: Rect,
        state: &SeedEspState,
        settings: &super::structures::Settings,
    ) -> f32 {
        let [x, y, w, h] = r;
        let mut right_edge = x + w;

        // Rightmost tab-specific control
        match self.tab {
            PickerTab::Esp(t @ (Tab::Structures | Tab::Biomes | Tab::Books)) => {
                let found_n = state.list_rows[t.index()].len();
                let found_lbl = if found_n > 0 { format!("Found ({found_n})") } else { "Found".to_owned() };
                let names = ["Catalog", found_lbl.as_str()];
                let cw = ui.width(names[0], medium(13)) + ui.width(names[1], medium(13)) + 52.0;
                right_edge -= cw;
                let picked = usize::from(self.list_mode[t.index()]);
                ui.choices([right_edge, y + 1.0, cw, h - 2.0], &names, picked, false, |n| {
                    if n == 0 { Hit::ViewCatalog } else { Hit::ViewFound }
                });
                right_edge -= 8.0;
            }
            PickerTab::Esp(Tab::Blocks) => {
                if self.can_add_typed(&settings.shown.0, &settings.hunted.0).is_some() {
                    let add_w = (ui.width("+ Add ID", bold(13)) + 24.0).round();
                    right_edge -= add_w;
                    let ar = [right_edge, y + 1.0, add_w, h - 2.0];
                    let over = ui.hover(ar);
                    ui.rect(ar, 8.0, if over { kit::mix(ui.cx.accent, 0xFFFF_FFFF, 0.2) } else { ui.cx.accent });
                    ui.line(ar, "+ Add ID", bold(13), ON_ACCENT, Align::Middle);
                    ui.hit(ar, Hit::AddTypedBlock);
                    right_edge -= 8.0;
                }
            }
            _ => {}
        }

        // All / Chosen segmented toggle (shown on catalog views)
        if !self.listing() && self.tab != PickerTab::Hunt {
            let tab_chosen = tab_active_count(self.tab, settings);
            let chosen_lbl = if tab_chosen > 0 { format!("Chosen ({tab_chosen})") } else { "Chosen".to_owned() };
            let names = ["All", chosen_lbl.as_str()];
            let cw = ui.width(names[0], medium(13)) + ui.width(names[1], medium(13)) + 52.0;
            right_edge -= cw;
            ui.choices([right_edge, y + 1.0, cw, h - 2.0], &names, usize::from(self.only_chosen), false, |n| {
                if n == 0 { Hit::FilterAll } else { Hit::FilterChosen }
            });
            right_edge -= 8.0;
        }

        // Search box fills remaining left width
        let field_w = (right_edge - x).max(160.0);
        let hint = match self.tab {
            PickerTab::Esp(Tab::Blocks) => "Search blocks or type any block ID...",
            PickerTab::Esp(Tab::Mobs) => "Search online players or mobs...",
            PickerTab::Esp(Tab::Books) => "Search enchantments...",
            PickerTab::Hunt => "Filter hunted targets...",
            _ => "Search...",
        };
        self.search.focused = true;
        ui.field([x, y, field_w, h], Some("search"), &self.search, hint, Hit::Search);
        if !self.search.text.is_empty() {
            let clear = [x + field_w - 30.0, y + 4.0, 26.0, h - 8.0];
            if ui.hover(clear) {
                ui.rect(clear, 6.0, S4);
            }
            ui.icon_in(clear, "x", 13.0, DIM);
            ui.hit(clear, Hit::ClearSearch);
        }

        y + h
    }

    fn draw_item_sources_bar(&self, ui: &mut H<'_>, area: [f32; 3], sources: &ItemSources) -> f32 {
        let [x, y, w] = area;
        let total = ItemSource::ALL.len();
        let active = sources.0.len();
        let summary = if active == total {
            format!("Search in: All {total} sources (Ground + structure chests)")
        } else if active == 0 {
            "Search in: Nowhere (select at least one source)".to_owned()
        } else if active == 1 && sources.allows_dropped() {
            "Search in: Ground drops only".to_owned()
        } else {
            let names: Vec<&str> = sources.0.iter().take(4).map(|s| s.label()).collect();
            let extra = if active > 4 { format!(" +{}", active - 4) } else { String::new() };
            format!("Search in ({active}/{total}): {}{extra}", names.join(", "))
        };

        let bar_h = 30.0;
        let bar = [x, y, w, bar_h];
        ui.rect(bar, 8.0, S2);
        let btn_lbl = if self.sources_open { "Hide filters" } else { "Filter sources" };
        let btn_w = (ui.width(btn_lbl, medium(12)) + 34.0).round();
        let br = [x + w - btn_w - 4.0, y + 3.0, btn_w, bar_h - 6.0];
        let over = ui.hover(br);
        ui.rect(br, 6.0, if self.sources_open || over { S4 } else { S3 });
        ui.line([br[0] + 8.0, br[1], br[2] - 24.0, br[3]], btn_lbl, medium(12), INK, Align::Left);
        ui.icon(
            if self.sources_open { "chevron-down" } else { "chevron-right" },
            [br[0] + br[2] - 18.0, br[1] + 6.0],
            12.0,
            DIM,
        );
        ui.hit(br, Hit::ToggleSources);

        ui.line(
            [x + 10.0, y, w - btn_w - 22.0, bar_h],
            &summary,
            medium(12),
            if active == 0 { kit::WARN } else { SOFT },
            Align::Left,
        );

        if !self.sources_open {
            return y + bar_h;
        }

        // Expanded source chips drawer
        let mut cx = x + 8.0;
        let mut cy = y + bar_h + 8.0;
        let chip_h = 22.0;
        let gap = 5.0;
        let max_x = x + w - 8.0;

        // First measure how tall the chip drawer will be by laying out rects
        let mut chips: Vec<(&str, bool, Hit, Rect)> = Vec::new();
        let mut push_chip = |text: &'static str, on: bool, hit: Hit| {
            let cw = (ui.width(text, medium(12)) + 16.0).round();
            if cx + cw > max_x && cx > x + 10.0 {
                cx = x + 8.0;
                cy += chip_h + gap;
            }
            chips.push((text, on, hit, [cx, cy, cw, chip_h]));
            cx += cw + gap;
        };

        push_chip("All", active == total, Hit::ItemSrcAll);
        push_chip("None", active == 0, Hit::ItemSrcNone);
        push_chip("Ground only", active == 1 && sources.allows_dropped(), Hit::ItemSrcGround);
        push_chip("Chests only", !sources.allows_dropped() && active == total - 1, Hit::ItemSrcStructures);
        for (i, src) in ItemSource::ALL.iter().enumerate() {
            push_chip(src.label(), sources.contains(*src), Hit::ItemSrc(i));
        }

        let drawer_top = y + bar_h + 4.0;
        let drawer_h = (cy + chip_h + 8.0) - drawer_top;
        ui.rect([x, drawer_top, w, drawer_h], 8.0, S1);
        ui.rim([x, drawer_top, w, drawer_h], 8.0);

        for (text, on, hit, cr) in chips {
            let chover = ui.hover(cr);
            let bg = if on {
                fade(ui.cx.accent, 0.24)
            } else if chover {
                S3
            } else {
                S2
            };
            ui.rect(cr, 6.0, bg);
            if on {
                ui.draws.push(Draw::Outline { r: cr, radius: 6.0, width: 1.0, color: fade(ui.cx.accent, 0.65) });
            }
            ui.line(cr, text, medium(12), if on || chover { INK } else { DIM }, Align::Middle);
            ui.hit(cr, hit);
        }

        drawer_top + drawer_h
    }

    fn draw_book_sources_bar(&self, ui: &mut H<'_>, area: [f32; 3], sources: &BookSources) -> f32 {
        let [x, y, w] = area;
        let total = BookSource::ALL.len();
        let active = sources.0.len();
        let summary = if active == total {
            format!("Loot chests: All {total} structures (seed-predicted)")
        } else if active == 0 {
            "Loot chests: None selected".to_owned()
        } else {
            let names: Vec<&str> = sources.0.iter().take(4).map(|s| s.label()).collect();
            let extra = if active > 4 { format!(" +{}", active - 4) } else { String::new() };
            format!("Loot chests ({active}/{total}): {}{extra}", names.join(", "))
        };

        let bar_h = 30.0;
        let bar = [x, y, w, bar_h];
        ui.rect(bar, 8.0, S2);
        let btn_lbl = if self.sources_open { "Hide filters" } else { "Filter chests" };
        let btn_w = (ui.width(btn_lbl, medium(12)) + 34.0).round();
        let br = [x + w - btn_w - 4.0, y + 3.0, btn_w, bar_h - 6.0];
        let over = ui.hover(br);
        ui.rect(br, 6.0, if self.sources_open || over { S4 } else { S3 });
        ui.line([br[0] + 8.0, br[1], br[2] - 24.0, br[3]], btn_lbl, medium(12), INK, Align::Left);
        ui.icon(
            if self.sources_open { "chevron-down" } else { "chevron-right" },
            [br[0] + br[2] - 18.0, br[1] + 6.0],
            12.0,
            DIM,
        );
        ui.hit(br, Hit::ToggleSources);

        ui.line(
            [x + 10.0, y, w - btn_w - 22.0, bar_h],
            &summary,
            medium(12),
            if active == 0 { kit::WARN } else { SOFT },
            Align::Left,
        );

        if !self.sources_open {
            return y + bar_h;
        }

        let mut cx = x + 8.0;
        let mut cy = y + bar_h + 8.0;
        let chip_h = 22.0;
        let gap = 5.0;
        let max_x = x + w - 8.0;

        let mut chips: Vec<(&str, bool, Hit, Rect)> = Vec::new();
        let mut push_chip = |text: &'static str, on: bool, hit: Hit| {
            let cw = (ui.width(text, medium(12)) + 16.0).round();
            if cx + cw > max_x && cx > x + 10.0 {
                cx = x + 8.0;
                cy += chip_h + gap;
            }
            chips.push((text, on, hit, [cx, cy, cw, chip_h]));
            cx += cw + gap;
        };

        push_chip("All", active == total, Hit::BookSrcAll);
        push_chip("None", active == 0, Hit::BookSrcNone);
        for (i, src) in BookSource::ALL.iter().enumerate() {
            push_chip(src.label(), sources.contains(*src), Hit::BookSrc(i));
        }

        let drawer_top = y + bar_h + 4.0;
        let drawer_h = (cy + chip_h + 8.0) - drawer_top;
        ui.rect([x, drawer_top, w, drawer_h], 8.0, S1);
        ui.rim([x, drawer_top, w, drawer_h], 8.0);

        for (text, on, hit, cr) in chips {
            let chover = ui.hover(cr);
            let bg = if on {
                fade(ui.cx.accent, 0.24)
            } else if chover {
                S3
            } else {
                S2
            };
            ui.rect(cr, 6.0, bg);
            if on {
                ui.draws.push(Draw::Outline { r: cr, radius: 6.0, width: 1.0, color: fade(ui.cx.accent, 0.65) });
            }
            ui.line(cr, text, medium(12), if on || chover { INK } else { DIM }, Align::Middle);
            ui.hit(cr, hit);
        }

        drawer_top + drawer_h
    }

    /// 2-column named cards for Structures, Biomes, and Loot Books.
    fn draw_card_grid(
        &mut self,
        ui: &mut H<'_>,
        area: Rect,
        state: &SeedEspState,
        settings: &super::structures::Settings,
        tab: Tab,
    ) -> Option<Inspected> {
        let catalog = &state.catalogs[tab.index()];
        let shown = shown_entries(catalog, settings, &self.search.text, self.only_chosen);
        if shown.is_empty() {
            let msg = empty_catalog_msg(catalog.is_empty(), self.only_chosen);
            ui.line(area, msg, medium(14), DIM, Align::Middle);
            self.scroll.lay(0.0, area[3]);
            return None;
        }

        let pad = 10.0;
        let inner_w = area[2] - pad * 2.0 - 8.0;
        let cols = if inner_w >= 520.0 { 2 } else { 1 };
        let card_w = ((inner_w - CARD_GAP * (cols - 1) as f32) / cols as f32).floor();
        let rows = shown.len().div_ceil(cols);
        let step_y = CARD_H + CARD_GAP;
        let content_h = pad * 2.0 + rows as f32 * step_y - CARD_GAP;
        let top = area[1] + pad + self.scroll.lay(content_h, area[3]);

        let mut hovered = None;
        for (idx, &cat_idx) in shown.iter().enumerate() {
            let e = &catalog[cat_idx];
            let col = idx % cols;
            let row = idx / cols;
            let cx = area[0] + pad + col as f32 * (card_w + CARD_GAP);
            let cy = top + row as f32 * step_y;
            let r = [cx, cy, card_w, CARD_H];
            if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                continue;
            }
            // Flush hover rect covers half the gap on each side so moving across cards never flickers
            let hover_rect = [r[0] - CARD_GAP * 0.5, r[1] - CARD_GAP * 0.5, r[2] + CARD_GAP, r[3] + CARD_GAP];
            let local_i = self.shown_ids.len();
            self.shown_ids.push(e.id.clone());

            let is_shown = settings.shown.0.contains(&e.id);
            let is_hunted = settings.hunted.0.contains(&e.id);
            let over = ui.hover(hover_rect);

            let sub = entry_subtitle(e, tab);
            draw_named_card(ui, r, e, &sub, is_shown, is_hunted, over, Hit::Entry(local_i));

            if over {
                hovered = Some(Inspected {
                    id: e.id.clone(),
                    name: e.name.clone(),
                    icon: e.icon.clone(),
                    face: e.face.clone(),
                    detail: sub,
                });
            }
        }
        hovered
    }

    /// Mobs tab: Online Players section (real skin heads + usernames) followed by large Mob icon grid.
    fn draw_mobs_view(
        &mut self,
        ui: &mut H<'_>,
        area: Rect,
        state: &SeedEspState,
        settings: &super::structures::Settings,
    ) -> Option<Inspected> {
        let catalog = &state.catalogs[Tab::Mobs.index()];
        let shown = shown_entries(catalog, settings, &self.search.text, self.only_chosen);
        if shown.is_empty() {
            let msg = empty_catalog_msg(catalog.is_empty(), self.only_chosen);
            ui.line(area, msg, medium(14), DIM, Align::Middle);
            self.scroll.lay(0.0, area[3]);
            return None;
        }

        let mut player_indices = Vec::new();
        let mut mob_indices = Vec::new();
        for cat_idx in shown {
            if catalog[cat_idx].id.starts_with(PLAYER_PREFIX) {
                player_indices.push(cat_idx);
            } else {
                mob_indices.push(cat_idx);
            }
        }

        let pad = 10.0;
        let inner_w = area[2] - pad * 2.0 - 8.0;
        let p_cols = if inner_w >= 520.0 { 2 } else { 1 };
        let p_card_w = ((inner_w - CARD_GAP * (p_cols - 1) as f32) / p_cols as f32).floor();
        let p_rows = player_indices.len().div_ceil(p_cols);
        let players_h = if player_indices.is_empty() { 0.0 } else { 24.0 + p_rows as f32 * (CARD_H + CARD_GAP) + 8.0 };

        let m_step = TILE + TILE_GAP;
        let m_cols = (((inner_w + TILE_GAP) / m_step).floor() as usize).max(4);
        let m_rows = mob_indices.len().div_ceil(m_cols);
        let mobs_h = if mob_indices.is_empty() { 0.0 } else { 24.0 + m_rows as f32 * m_step };

        let content_h = pad * 2.0 + players_h + mobs_h;
        let mut y = area[1] + pad + self.scroll.lay(content_h, area[3]);
        let mut hovered = None;

        if !player_indices.is_empty() {
            if y + 20.0 >= area[1] && y <= area[1] + area[3] {
                ui.text([area[0] + pad, y + 2.0], &format!("Online players ({})", player_indices.len()), bold(12), DIM);
            }
            y += 24.0;
            for (idx, &cat_idx) in player_indices.iter().enumerate() {
                let e = &catalog[cat_idx];
                let col = idx % p_cols;
                let row = idx / p_cols;
                let r = [
                    area[0] + pad + col as f32 * (p_card_w + CARD_GAP),
                    y + row as f32 * (CARD_H + CARD_GAP),
                    p_card_w,
                    CARD_H,
                ];
                if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                    continue;
                }
                let hover_rect = [r[0] - CARD_GAP * 0.5, r[1] - CARD_GAP * 0.5, r[2] + CARD_GAP, r[3] + CARD_GAP];
                let local_i = self.shown_ids.len();
                self.shown_ids.push(e.id.clone());
                let is_shown = settings.shown.0.contains(&e.id);
                let is_hunted = settings.hunted.0.contains(&e.id);
                let over = ui.hover(hover_rect);
                let sub = "Online player".to_owned();
                draw_named_card(ui, r, e, &sub, is_shown, is_hunted, over, Hit::Entry(local_i));
                if over {
                    hovered = Some(Inspected {
                        id: e.id.clone(),
                        name: e.name.clone(),
                        icon: e.icon.clone(),
                        face: e.face.clone(),
                        detail: sub,
                    });
                }
            }
            y += p_rows as f32 * (CARD_H + CARD_GAP) + 8.0;
        }

        if !mob_indices.is_empty() {
            if y + 20.0 >= area[1] && y <= area[1] + area[3] {
                ui.text([area[0] + pad, y + 2.0], &format!("Mobs & entities ({})", mob_indices.len()), bold(12), DIM);
            }
            y += 24.0;
            // Center the grid horizontally inside inner_w
            let grid_w = m_cols as f32 * m_step - TILE_GAP;
            let x0 = area[0] + pad + ((inner_w - grid_w) * 0.5).max(0.0).floor();

            for (idx, &cat_idx) in mob_indices.iter().enumerate() {
                let e = &catalog[cat_idx];
                let col = idx % m_cols;
                let row = idx / m_cols;
                let r = [x0 + col as f32 * m_step, y + row as f32 * m_step, TILE, TILE];
                if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                    continue;
                }
                let hover_rect = [r[0] - TILE_GAP * 0.5, r[1] - TILE_GAP * 0.5, r[2] + TILE_GAP, r[3] + TILE_GAP];
                let local_i = self.shown_ids.len();
                self.shown_ids.push(e.id.clone());
                let is_shown = settings.shown.0.contains(&e.id);
                let is_hunted = settings.hunted.0.contains(&e.id);
                let over = ui.hover(hover_rect);
                draw_icon_tile(ui, r, e, is_shown, is_hunted, over, Hit::Entry(local_i));
                if over {
                    hovered = Some(Inspected {
                        id: e.id.clone(),
                        name: e.name.clone(),
                        icon: e.icon.clone(),
                        face: e.face.clone(),
                        detail: entry_subtitle(e, Tab::Mobs),
                    });
                }
            }
        }

        hovered
    }

    /// Large-icon visual grid for Blocks and Items (62x62 tiles, 38x38 icons, flush hover hitboxes).
    fn draw_tile_grid(
        &mut self,
        ui: &mut H<'_>,
        area: Rect,
        state: &SeedEspState,
        settings: &super::structures::Settings,
        tab: Tab,
    ) -> Option<Inspected> {
        let catalog = &state.catalogs[tab.index()];
        let shown = shown_entries(catalog, settings, &self.search.text, self.only_chosen);
        if shown.is_empty() {
            let msg = empty_catalog_msg(catalog.is_empty(), self.only_chosen);
            ui.line(area, msg, medium(14), DIM, Align::Middle);
            self.scroll.lay(0.0, area[3]);
            return None;
        }

        let pad = 10.0;
        let inner_w = area[2] - pad * 2.0 - 8.0;
        let step = TILE + TILE_GAP;
        let cols = (((inner_w + TILE_GAP) / step).floor() as usize).max(4);
        let rows = shown.len().div_ceil(cols);
        let grid_w = cols as f32 * step - TILE_GAP;
        let x0 = area[0] + pad + ((inner_w - grid_w) * 0.5).max(0.0).floor();
        let content_h = pad * 2.0 + rows as f32 * step - TILE_GAP;
        let top = area[1] + pad + self.scroll.lay(content_h, area[3]);

        let mut hovered = None;
        for (idx, &cat_idx) in shown.iter().enumerate() {
            let e = &catalog[cat_idx];
            let col = idx % cols;
            let row = idx / cols;
            let r = [x0 + col as f32 * step, top + row as f32 * step, TILE, TILE];
            if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                continue;
            }
            // Flush hover cell spans half-gap on every side -> zero dead space between tiles
            let hover_rect = [r[0] - TILE_GAP * 0.5, r[1] - TILE_GAP * 0.5, r[2] + TILE_GAP, r[3] + TILE_GAP];
            let local_i = self.shown_ids.len();
            self.shown_ids.push(e.id.clone());

            let is_shown = settings.shown.0.contains(&e.id);
            let is_hunted = settings.hunted.0.contains(&e.id);
            let over = ui.hover(hover_rect);

            draw_icon_tile(ui, r, e, is_shown, is_hunted, over, Hit::Entry(local_i));

            if over {
                hovered = Some(Inspected {
                    id: e.id.clone(),
                    name: e.name.clone(),
                    icon: e.icon.clone(),
                    face: e.face.clone(),
                    detail: entry_subtitle(e, tab),
                });
            }
        }
        hovered
    }

    /// Found Locations list view for Structures, Biomes, and Loot Books (clickable to pin to Hunt compass).
    fn draw_found_list(&mut self, ui: &mut H<'_>, area: Rect, state: &SeedEspState, tab: Tab) {
        let rows = &state.list_rows[tab.index()];
        let query = self.search.text.trim().to_lowercase();
        let filtered: Vec<&super::structures::ListRow> = rows
            .iter()
            .filter(|r| {
                query.is_empty() || r.text.to_lowercase().contains(&query) || r.subtitle.to_lowercase().contains(&query)
            })
            .collect();

        if filtered.is_empty() {
            let msg = if state.seed.is_none() {
                "World seed unknown — open Seed Cracker or enter the seed first."
            } else if rows.is_empty() {
                "No locations found yet — pick targets in Catalog and enable Seed ESP."
            } else {
                "No locations match your search."
            };
            ui.line(area, msg, medium(14), DIM, Align::Middle);
            self.scroll.lay(0.0, area[3]);
            return;
        }

        let pad = 10.0;
        let gap = 6.0;
        let step = LIST_ROW_H + gap;
        let content_h = pad * 2.0 + filtered.len() as f32 * step - gap;
        let top = area[1] + pad + self.scroll.lay(content_h, area[3]);

        for (vis_idx, row) in filtered.iter().enumerate() {
            let r = [area[0] + pad, top + vis_idx as f32 * step, area[2] - pad * 2.0 - 8.0, LIST_ROW_H];
            if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                continue;
            }
            let is_pinned = row.kind.zip(row.chunk).is_some_and(|(kind, chunk)| state.pin == Some(Pin { kind, chunk }));
            let over = ui.hover(r);
            let bg = if is_pinned {
                HUNT_BG
            } else if over {
                S3
            } else {
                S2
            };
            ui.rect(r, 9.0, bg);
            if is_pinned {
                ui.draws.push(Draw::Outline { r, radius: 9.0, width: 1.5, color: HUNTED });
            }

            let col = row.color | 0xFF00_0000;
            ui.rect([r[0] + 6.0, r[1] + 9.0, 4.0, r[3] - 18.0], 2.0, col);

            // Right-side pin badge + distance
            let pin_lbl = if is_pinned { "Pinned" } else { "Pin" };
            let pin_w = 64.0;
            let pr = [r[0] + r[2] - pin_w - 8.0, r[1] + 11.0, pin_w, 26.0];
            if row.kind.is_some() {
                ui.rect(
                    pr,
                    6.0,
                    if is_pinned {
                        HUNTED
                    } else if over {
                        S4
                    } else {
                        S3
                    },
                );
                ui.line(pr, pin_lbl, bold(11), if is_pinned { ON_ACCENT } else { INK }, Align::Middle);
            }

            let mut text_right = if row.kind.is_some() { pr[0] - 10.0 } else { r[0] + r[2] - 10.0 };
            if let Some(dist) = row.distance {
                let dt = format!("{dist} m");
                let dw = ui.width(&dt, bold(13)) + 8.0;
                text_right -= dw;
                ui.line([text_right, r[1], dw, r[3]], &dt, bold(13), col, Align::Right);
                text_right -= 8.0;
            }

            let tx = r[0] + 18.0;
            let tw = (text_right - tx).max(80.0);
            if row.subtitle.is_empty() {
                ui.line([tx, r[1], tw, r[3]], &row.text, bold(13), INK, Align::Left);
            } else {
                ui.line([tx, r[1] + 5.0, tw, 18.0], &row.text, bold(13), INK, Align::Left);
                ui.line([tx, r[1] + 24.0, tw, 18.0], &row.subtitle, medium(12), DIM, Align::Left);
            }

            if row.kind.is_some() {
                let idx = self.list_snapshot.len();
                self.list_snapshot.push((row.kind, row.chunk));
                ui.hit(r, Hit::ListRow(idx));
            }
        }
    }

    fn draw_hunt_view(
        &mut self,
        ui: &mut H<'_>,
        area: Rect,
        state: &SeedEspState,
        settings: &super::structures::Settings,
    ) {
        let query = self.search.text.trim().to_lowercase();
        let entries: Vec<(String, String, String, Option<String>)> = settings
            .hunted
            .0
            .iter()
            .filter_map(|id| {
                let found = find_entry(state, id);
                let name = found.map_or_else(|| pretty_entry_id(id), |e| e.name.clone());
                let icon = found.map_or_else(String::new, |e| e.icon.clone());
                let face = found.and_then(|e| e.face.clone());
                if !query.is_empty() && !id.to_lowercase().contains(&query) && !name.to_lowercase().contains(&query) {
                    return None;
                }
                Some((id.clone(), name, icon, face))
            })
            .collect();

        let pad = 12.0;
        let row_h = 40.0;
        let pin_h = if state.pin.is_some() { 64.0 } else { 0.0 };
        let hunted_h = 26.0 + entries.len().max(1) as f32 * (row_h + 6.0) + 12.0;
        let nearest_n = state.targets.len().min(12);
        let nearest_h = if nearest_n > 0 { 26.0 + nearest_n as f32 * 34.0 + 8.0 } else { 0.0 };
        let content_h = pad * 2.0 + pin_h + hunted_h + nearest_h;
        let mut y = area[1] + pad + self.scroll.lay(content_h, area[3]);
        let row_w = area[2] - pad * 2.0 - 8.0;

        if let Some(pin) = state.pin {
            let r = [area[0] + pad, y, row_w, 52.0];
            if r[1] + r[3] >= area[1] && r[1] <= area[1] + area[3] {
                let over = ui.hover(r);
                ui.rect(r, 10.0, if over { S3 } else { HUNT_BG });
                ui.draws.push(Draw::Outline { r, radius: 10.0, width: 1.5, color: HUNTED });
                ui.icon("compass", [r[0] + 12.0, r[1] + 16.0], 20.0, HUNTED);
                let title = format!("Pinned: {}", structure_label(STRUCTURES[pin.kind].key));
                let coords = format!(
                    "Chunk ({}, {})  ·  Block ({}, {})",
                    pin.chunk[0],
                    pin.chunk[1],
                    pin.chunk[0] * 16 + 8,
                    pin.chunk[1] * 16 + 8
                );
                ui.line([r[0] + 42.0, r[1] + 7.0, r[2] - 126.0, 18.0], &title, bold(14), HUNTED, Align::Left);
                ui.line([r[0] + 42.0, r[1] + 27.0, r[2] - 126.0, 16.0], &coords, medium(12), SOFT, Align::Left);
                let ur = [r[0] + r[2] - 78.0, r[1] + 13.0, 68.0, 26.0];
                ui.rect(ur, 6.0, if over { S4 } else { S3 });
                ui.line(ur, "Unpin", medium(12), INK, Align::Middle);
                ui.hit(r, Hit::Unpin);
            }
            y += 64.0;
        }

        if y + 20.0 >= area[1] && y <= area[1] + area[3] {
            ui.text([area[0] + pad, y + 2.0], &format!("Hunted targets ({})", entries.len()), bold(12), DIM);
        }
        y += 26.0;

        if entries.is_empty() {
            if y + row_h >= area[1] && y <= area[1] + area[3] {
                let r = [area[0] + pad, y, row_w, row_h];
                ui.rect(r, 8.0, S2);
                ui.line(
                    r,
                    "Right-click any structure, biome, block, item, book, or mob to hunt it.",
                    medium(13),
                    DIM,
                    Align::Middle,
                );
            }
            y += row_h + 18.0;
        } else {
            for (id, name, icon, face) in entries {
                let r = [area[0] + pad, y, row_w, row_h];
                y += row_h + 6.0;
                if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                    continue;
                }
                let over = ui.hover(r);
                ui.rect(r, 8.0, if over { S3 } else { S2 });
                if let Some(who) = face {
                    ui.draws.push(Draw::Head { who, at: [r[0] + 10.0, r[1] + 8.0], size: 24.0 });
                } else if !icon.is_empty() {
                    ui.draws.push(Draw::Stack { id: icon, at: [r[0] + 10.0, r[1] + 8.0], size: 24.0 });
                }
                let tab_tag = Tab::of(&id).label();
                ui.line([r[0] + 44.0, r[1] + 3.0, r[2] - 130.0, 18.0], &name, bold(13), HUNTED, Align::Left);
                ui.line([r[0] + 44.0, r[1] + 21.0, r[2] - 130.0, 16.0], tab_tag, medium(12), DIM, Align::Left);
                let rm = [r[0] + r[2] - 76.0, r[1] + 8.0, 68.0, 24.0];
                ui.rect(rm, 6.0, if over { S4 } else { S3 });
                ui.line(rm, "Remove", medium(12), kit::BAD, Align::Middle);
                let idx = self.hunt_entries.len();
                self.hunt_entries.push(id);
                ui.hit(r, Hit::HuntEntry(idx));
            }
            y += 12.0;
        }

        if nearest_n > 0 {
            if y + 20.0 >= area[1] && y <= area[1] + area[3] {
                ui.text(
                    [area[0] + pad, y + 2.0],
                    &format!("Active nearest targets ({})", state.targets.len()),
                    bold(12),
                    GOOD,
                );
            }
            y += 26.0;
            for t in state.targets.iter().take(12) {
                let r = [area[0] + pad, y, row_w, 30.0];
                y += 34.0;
                if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                    continue;
                }
                ui.rect(r, 7.0, S2);
                let dist = format!("{:.0} m", t.distance);
                let coords = format!("{:.0}, {:.0}, {:.0}", t.at[0], t.at[1], t.at[2]);
                ui.line([r[0] + 10.0, r[1], r[2] - 170.0, r[3]], &t.label, medium(13), INK, Align::Left);
                ui.line([r[0] + r[2] - 160.0, r[1], 95.0, r[3]], &coords, medium(12), DIM, Align::Right);
                ui.line([r[0] + r[2] - 62.0, r[1], 52.0, r[3]], &dist, bold(12), GOOD, Align::Right);
            }
        }
    }

    fn draw_sidebar(&self, ui: &mut H<'_>, r: Rect, settings: &super::structures::Settings) {
        let [x, y, w, h] = r;

        // Bottom action buttons anchored cleanly at the foot of the sidebar
        let done_h = 36.0;
        let clear_h = 32.0;
        let done_y = y + h - done_h;
        let clear_y = done_y - 8.0 - clear_h;

        let clear_label = match self.tab {
            PickerTab::Hunt => "Clear Hunt list",
            PickerTab::Esp(t) => match t {
                Tab::Structures => "Clear Structures",
                Tab::Biomes => "Clear Biomes",
                Tab::Blocks => "Clear Blocks",
                Tab::Items => "Clear Items",
                Tab::Books => "Clear Loot Books",
                Tab::Mobs => "Clear Mobs",
            },
        };
        ui.button([x, clear_y, w, clear_h], clear_label, Some("trash-2"), Look::Bad, Hit::ClearTab);
        ui.button([x, done_y, w, done_h], "Done", None, Look::Main, Hit::Close);

        // Top card: Sticky Entry Inspector (zero flicker!)
        let insp_h = 186.0;
        let insp_r = [x, y, w, insp_h];
        ui.rect(insp_r, 12.0, S1);
        ui.rim(insp_r, 12.0);
        self.draw_inspector_card(ui, insp_r, settings);

        // Middle card: Tab Settings
        let set_y = y + insp_h + 10.0;
        let set_h = (clear_y - 10.0 - set_y).max(120.0);
        let set_r = [x, set_y, w, set_h];
        ui.rect(set_r, 12.0, S1);
        ui.rim(set_r, 12.0);
        self.draw_settings_card(ui, set_r, settings);
    }

    fn draw_inspector_card(&self, ui: &mut H<'_>, r: Rect, settings: &super::structures::Settings) {
        let [x, y, w, h] = r;
        let p = 14.0;

        let Some(item) = &self.inspected else {
            ui.text([x + p, y + p], "Inspector", bold(12), FAINT);
            let tab_n = tab_active_count(self.tab, settings);
            let headline = match self.tab {
                PickerTab::Hunt => format!("{tab_n} hunted target(s)"),
                PickerTab::Esp(t) => format!("{} · {tab_n} active", t.label()),
            };
            ui.line([x + p, y + p + 26.0, w - 2.0 * p, 22.0], &headline, bold(15), INK, Align::Left);
            let body = match self.tab {
                PickerTab::Esp(Tab::Books) => {
                    "Seed-predicted enchanted books in structure loot chests. For villager books, use Villager Roller."
                }
                PickerTab::Esp(Tab::Blocks) => {
                    "Hover any block to inspect. Enable Predict by seed to locate blocks beyond loaded chunks."
                }
                PickerTab::Hunt => "Pinned and hunted targets guide the Hunt compass, beacon beam, and tracer.",
                _ => "Hover any entry on the left to inspect its details and toggle ESP or Hunt.",
            };
            ui.paragraph([x + p, y + p + 56.0], w - 2.0 * p, body, medium(12), DIM);
            return;
        };

        // Preview well (56x56 with 44x44 icon/head!)
        let well = [x + p, y + p, 56.0, 56.0];
        let is_shown = settings.shown.0.contains(&item.id);
        let is_hunted = settings.hunted.0.contains(&item.id);
        ui.rect(well, 10.0, if is_shown { ESP_BG } else { S2 });
        if is_hunted {
            ui.draws.push(Draw::Outline { r: well, radius: 10.0, width: 1.5, color: HUNTED });
        }
        if let Some(who) = &item.face {
            ui.draws.push(Draw::Head { who: who.clone(), at: [well[0] + 6.0, well[1] + 6.0], size: 44.0 });
        } else if !item.icon.is_empty() {
            ui.draws.push(Draw::Stack { id: item.icon.clone(), at: [well[0] + 6.0, well[1] + 6.0], size: 44.0 });
        } else {
            let abbr: String = item.name.chars().take(2).collect();
            ui.line(well, &abbr, bold(16), INK, Align::Middle);
        }

        // Name + short ID beside preview well
        let nx = well[0] + well[2] + 12.0;
        let nw = (x + w - p - nx).max(60.0);
        let lines = kit::wrap(&item.name, nw, bold(15), ui.cx.width);
        for (idx, line) in lines.iter().take(2).enumerate() {
            ui.line([nx, y + p + idx as f32 * 19.0, nw, 19.0], line, bold(15), INK, Align::Left);
        }
        let short_id = strip_prefixes(&item.id);
        ui.line([nx, y + p + 40.0, nw, 17.0], short_id, medium(12), FAINT, Align::Left);

        // Detail subtitle (wrapped cleanly up to 2 lines)
        let dy = well[1] + well[3] + 12.0;
        let dlines = kit::wrap(&item.detail, w - 2.0 * p, medium(12), ui.cx.width);
        for (idx, line) in dlines.iter().take(2).enumerate() {
            ui.line([x + p, dy + idx as f32 * 16.0, w - 2.0 * p, 16.0], line, medium(12), SOFT, Align::Left);
        }

        // Interactive ESP + Hunt status buttons inside Inspector
        let by = y + h - p - 30.0;
        let bw = ((w - 2.0 * p - 8.0) / 2.0).floor();
        let er = [x + p, by, bw, 30.0];
        let e_over = ui.hover(er);
        ui.rect(
            er,
            8.0,
            if is_shown {
                if e_over { ESP_BG_HOVER } else { ESP_BG }
            } else if e_over {
                S3
            } else {
                S2
            },
        );
        if is_shown {
            ui.draws.push(Draw::Outline { r: er, radius: 8.0, width: 1.0, color: ESP_GREEN });
        }
        ui.line(
            er,
            if is_shown { "ESP: ON" } else { "ESP: OFF" },
            bold(12),
            if is_shown { ESP_GREEN } else { DIM },
            Align::Middle,
        );
        ui.hit(er, Hit::InspectToggleEsp);

        let hr = [x + p + bw + 8.0, by, w - 2.0 * p - bw - 8.0, 30.0];
        let h_over = ui.hover(hr);
        ui.rect(
            hr,
            8.0,
            if is_hunted {
                HUNT_BG
            } else if h_over {
                S3
            } else {
                S2
            },
        );
        if is_hunted {
            ui.draws.push(Draw::Outline { r: hr, radius: 8.0, width: 1.0, color: HUNTED });
        }
        ui.line(
            hr,
            if is_hunted { "Hunt: ON" } else { "Hunt: OFF" },
            bold(12),
            if is_hunted { HUNTED } else { DIM },
            Align::Middle,
        );
        ui.hit(hr, Hit::InspectToggleHunt);
    }

    fn draw_settings_card(&self, ui: &mut H<'_>, r: Rect, settings: &super::structures::Settings) {
        let [x, y, w, _h] = r;
        let p = 14.0;
        let tab = match self.tab {
            PickerTab::Esp(t) => t,
            PickerTab::Hunt => Tab::Structures,
        };
        let look = settings.look(tab);

        let heading = match self.tab {
            PickerTab::Hunt => "Hunt & Structure Display".to_owned(),
            PickerTab::Esp(t) => format!("{} Settings", t.label()),
        };
        ui.text([x + p, y + p], &heading, bold(12), FAINT);

        let mut cy = y + p + 26.0;
        let row_w = w - 2.0 * p;

        // Style selector (for Mobs, Blocks, Items)
        if !settings.counts(tab) {
            let lbl = look.style.label(tab);
            let bw = (ui.width(lbl, medium(12)) + 22.0).max(86.0).round();
            let br = [x + p + row_w - bw, cy + 2.0, bw, 24.0];
            let over = ui.hover(br);
            ui.line([x + p, cy, row_w - bw - 8.0, 28.0], "Highlight style", medium(13), SOFT, Align::Left);
            ui.rect(br, 7.0, if over { S4 } else { S3 });
            ui.line(br, lbl, medium(12), INK, Align::Middle);
            ui.hit(br, Hit::Style);
            cy += 34.0;
        }

        // Tracers switch
        draw_switch_row(ui, [x + p, cy, row_w, 28.0], "Tracers", look.tracers, Hit::Tracers);
        cy += 32.0;

        // Labels switch
        draw_switch_row(ui, [x + p, cy, row_w, 28.0], "Labels", look.labels, Hit::Labels);
        cy += 34.0;

        // Tab-specific settings
        match tab {
            Tab::Blocks => {
                draw_switch_row(
                    ui,
                    [x + p, cy, row_w, 28.0],
                    "Predict by seed",
                    settings.blocks_by_seed,
                    Hit::BlocksBySeed,
                );
                cy += 36.0;

                // Block scan radius stepper with crystal-clear units (blocks + chunks)
                let blocks = settings.range * 16;
                let value = format!("{blocks} blocks");
                let sub = format!("{} chunks · Loaded + Seed", settings.range);
                draw_stepper_row(
                    ui,
                    [x + p, cy, row_w, 46.0],
                    "Block scan radius",
                    &value,
                    &sub,
                    settings.range > RANGES[0],
                    settings.range < RANGES[RANGES.len() - 1],
                    Hit::RangeDec,
                    Hit::RangeInc,
                );
            }
            Tab::Mobs => {
                draw_switch_row(ui, [x + p, cy, row_w, 28.0], "Player gear", settings.gear, Hit::Gear);
            }
            Tab::Structures | Tab::Biomes | Tab::Books | Tab::Items => {
                let value = format!("{} nearest", settings.count);
                let sub = match tab {
                    Tab::Books => "Loot chests shown per book",
                    Tab::Items => "Loot structures per item",
                    Tab::Biomes => "Locations shown per biome",
                    _ => "Locations shown per structure",
                };
                draw_stepper_row(
                    ui,
                    [x + p, cy, row_w, 46.0],
                    "Max locations",
                    &value,
                    sub,
                    settings.count > COUNTS[0],
                    settings.count < COUNTS[COUNTS.len() - 1],
                    Hit::CountDec,
                    Hit::CountInc,
                );
            }
        }
    }

    fn draw_legend(&self, ui: &mut H<'_>, r: Rect) {
        let [x, y, w, h] = r;
        ui.rect(r, 8.0, S1);
        let mut cx = x + 12.0;
        let cy = y + (h - 8.0) * 0.5;

        let items: [(Option<Argb>, &str); 4] = [
            (Some(ESP_GREEN), "Left-click: Toggle ESP"),
            (Some(HUNTED), "Right-click: Toggle Hunt"),
            (None, "Scroll: Browse"),
            (None, "Esc: Close"),
        ];
        for (i, (dot, text)) in items.iter().enumerate() {
            if i > 0 {
                let sep = "·";
                let sw = ui.width(sep, medium(12));
                ui.line([cx, y, sw + 4.0, h], sep, medium(12), FAINT, Align::Middle);
                cx += sw + 14.0;
            }
            if let Some(col) = dot {
                ui.rect([cx, cy, 8.0, 8.0], 4.0, *col);
                cx += 13.0;
            }
            let tw = ui.width(text, medium(12));
            if cx + tw > x + w - 8.0 {
                break;
            }
            ui.line([cx, y, tw + 2.0, h], text, medium(12), DIM, Align::Left);
            cx += tw + 10.0;
        }
    }

    fn listing(&self) -> bool {
        match self.tab {
            PickerTab::Esp(t) => self.list_mode[t.index()],
            PickerTab::Hunt => false,
        }
    }

    fn can_add_typed(
        &self,
        shown: &std::collections::BTreeSet<String>,
        hunted: &std::collections::BTreeSet<String>,
    ) -> Option<String> {
        let raw = self.search.text.trim();
        if raw.is_empty() {
            return None;
        }
        let id =
            normalize(&format!("{}{}", super::structures::BLOCK_PREFIX, raw.strip_prefix("block:").unwrap_or(raw)))?;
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
                    if self.tab != t {
                        self.tab = t;
                        self.scroll.at = 0.0;
                        self.sources_open = false;
                        self.inspected = None;
                    }
                    return vec![EspAct::PlayClick];
                }
            }
        }
        match hit {
            Hit::Shade | Hit::Close => vec![EspAct::Close],
            Hit::Pane | Hit::Search => Vec::new(),
            Hit::CopySeed => {
                if let Some(seed) = state.seed {
                    self.status_flash = Some(("Seed copied!".to_owned(), now_ms_approx() + 1800));
                    return vec![EspAct::PlayClick, EspAct::CopySeed(seed)];
                }
                Vec::new()
            }
            Hit::ClearSearch => {
                self.search.text.clear();
                self.search.all = false;
                self.scroll.at = 0.0;
                vec![EspAct::PlayClick]
            }
            Hit::FilterAll => {
                self.only_chosen = false;
                self.scroll.at = 0.0;
                vec![EspAct::PlayClick]
            }
            Hit::FilterChosen => {
                self.only_chosen = true;
                self.scroll.at = 0.0;
                vec![EspAct::PlayClick]
            }
            Hit::ViewCatalog => {
                if let PickerTab::Esp(t) = self.tab {
                    self.list_mode[t.index()] = false;
                    self.scroll.at = 0.0;
                    return vec![EspAct::PlayClick];
                }
                Vec::new()
            }
            Hit::ViewFound => {
                if let PickerTab::Esp(t) = self.tab {
                    self.list_mode[t.index()] = true;
                    self.scroll.at = 0.0;
                    return vec![EspAct::PlayClick];
                }
                Vec::new()
            }
            Hit::ToggleSources => {
                self.sources_open = !self.sources_open;
                vec![EspAct::PlayClick]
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
                    self.inspected = Some(Inspected {
                        name: pretty_entry_id(&id),
                        icon: id.strip_prefix("block:").unwrap_or(&id).to_owned(),
                        face: None,
                        detail: "Custom block ID · Loaded chunks & world seed".to_owned(),
                        id,
                    });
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
            Hit::ItemSrcGround => {
                state.change(|s| s.item_sources = ItemSources::ground_only());
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::ItemSrcStructures => {
                state.change(|s| s.item_sources = ItemSources::structures_only());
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
                state.change(|s| s.book_sources = BookSources::all());
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::BookSrcNone => {
                state.change(|s| s.book_sources = BookSources::none());
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::BookSrc(i) => {
                if let Some(src) = BookSource::ALL.get(i).copied() {
                    state.change(|s| {
                        s.book_sources.toggle(src);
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
            Hit::InspectToggleEsp => {
                let Some(id) = self.inspected.as_ref().map(|i| i.id.clone()) else {
                    return Vec::new();
                };
                state.change(|s| {
                    s.shown.toggle(&id);
                });
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::InspectToggleHunt => {
                let Some(id) = self.inspected.as_ref().map(|i| i.id.clone()) else {
                    return Vec::new();
                };
                state.change(|s| {
                    s.hunted.toggle(&id);
                });
                state.hunt.forget();
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::ListRow(i) => {
                let Some((Some(kind), Some(chunk))) = self.list_snapshot.get(i).copied() else {
                    return Vec::new();
                };
                let pin = Pin { kind, chunk };
                state.pin = if state.pin == Some(pin) { None } else { Some(pin) };
                vec![EspAct::PlayClick, EspAct::StateChanged]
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
            Hit::Style => {
                let tab = self.active_esp_tab();
                state.change(|s| {
                    let next = s.look(tab).style.next();
                    s.look_mut(tab).style = next;
                });
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::Tracers => {
                let tab = self.active_esp_tab();
                state.change(|s| {
                    let l = s.look_mut(tab);
                    l.tracers = !l.tracers;
                });
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::Labels => {
                let tab = self.active_esp_tab();
                state.change(|s| {
                    let l = s.look_mut(tab);
                    l.labels = !l.labels;
                });
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::Gear => {
                state.change(|s| s.gear = !s.gear);
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::RangeDec => {
                state.change(|s| s.range = s.prev_range());
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::RangeInc => {
                state.change(|s| s.range = s.next_range());
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::CountDec => {
                state.change(|s| s.count = s.prev_count());
                vec![EspAct::PlayClick, EspAct::Save, EspAct::StateChanged]
            }
            Hit::CountInc => {
                state.change(|s| s.count = s.next_count());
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

    fn active_esp_tab(&self) -> Tab {
        match self.tab {
            PickerTab::Esp(t) => t,
            PickerTab::Hunt => Tab::Structures,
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
                self.inspected = Some(Inspected {
                    name: pretty_entry_id(&id),
                    icon: id.strip_prefix("block:").unwrap_or(&id).to_owned(),
                    face: None,
                    detail: "Custom block ID · Loaded chunks & world seed".to_owned(),
                    id,
                });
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

fn draw_named_card(
    ui: &mut H<'_>,
    r: Rect,
    e: &Entry,
    subtitle: &str,
    is_shown: bool,
    is_hunted: bool,
    over: bool,
    hit: Hit,
) {
    let bg = if is_shown {
        if over { ESP_BG_HOVER } else { ESP_BG }
    } else if is_hunted {
        if over { S3 } else { HUNT_BG }
    } else if over {
        S3
    } else {
        S2
    };
    ui.rect(r, 10.0, bg);
    if is_hunted {
        ui.draws.push(Draw::Outline { r, radius: 10.0, width: 1.5, color: HUNTED });
    } else if is_shown {
        ui.draws.push(Draw::Outline { r, radius: 10.0, width: 1.0, color: fade(ESP_GREEN, 0.7) });
    } else if over {
        ui.rim(r, 10.0);
    }

    // Icon well (42x42 with 32x32 icon/head)
    let well = [r[0] + 6.0, r[1] + 6.0, 42.0, 42.0];
    ui.rect(well, 8.0, S1);
    if let Some(who) = &e.face {
        ui.draws.push(Draw::Head { who: who.clone(), at: [well[0] + 5.0, well[1] + 5.0], size: 32.0 });
    } else if !e.icon.is_empty() {
        ui.draws.push(Draw::Stack { id: e.icon.clone(), at: [well[0] + 5.0, well[1] + 5.0], size: 32.0 });
    } else {
        let abbr: String = e.name.chars().take(2).collect();
        ui.line(well, &abbr, bold(13), INK, Align::Middle);
    }

    // Status pills on the right edge
    let mut right = r[0] + r[2] - 8.0;
    if is_hunted {
        let pw = 46.0;
        right -= pw;
        let pr = [right, r[1] + 17.0, pw, 20.0];
        ui.rect(pr, 5.0, HUNTED);
        ui.line(pr, "HUNT", bold(11), ON_ACCENT, Align::Middle);
        right -= 4.0;
    }
    if is_shown {
        let pw = 36.0;
        right -= pw;
        let pr = [right, r[1] + 17.0, pw, 20.0];
        ui.rect(pr, 5.0, ESP_GREEN);
        ui.line(pr, "ESP", bold(11), ON_ACCENT, Align::Middle);
        right -= 4.0;
    }

    let tx = well[0] + well[2] + 10.0;
    let tw = (right - tx).max(60.0);
    ui.line([tx, r[1] + 7.0, tw, 19.0], &e.name, bold(13), INK, Align::Left);
    ui.line(
        [tx, r[1] + 28.0, tw, 18.0],
        subtitle,
        medium(12),
        if is_shown || is_hunted { SOFT } else { DIM },
        Align::Left,
    );

    ui.hit(r, hit);
}

fn draw_icon_tile(ui: &mut H<'_>, r: Rect, e: &Entry, is_shown: bool, is_hunted: bool, over: bool, hit: Hit) {
    let bg = if is_shown {
        if over { ESP_BG_HOVER } else { ESP_BG }
    } else if is_hunted {
        if over { S3 } else { HUNT_BG }
    } else if over {
        S3
    } else {
        S2
    };
    ui.rect(r, 10.0, bg);

    if is_hunted {
        ui.draws.push(Draw::Outline { r, radius: 10.0, width: 2.0, color: HUNTED });
    } else if is_shown {
        ui.draws.push(Draw::Outline { r, radius: 10.0, width: 1.25, color: fade(ESP_GREEN, 0.8) });
    } else if over {
        ui.draws.push(Draw::Outline { r, radius: 10.0, width: 1.0, color: 0x44FF_FFFF });
    }

    let off = ((r[2] - TILE_ICON) * 0.5).floor();
    let icon_at = [r[0] + off, r[1] + off];
    if let Some(who) = &e.face {
        ui.draws.push(Draw::Head { who: who.clone(), at: icon_at, size: TILE_ICON });
    } else if !e.icon.is_empty() {
        ui.draws.push(Draw::Stack { id: e.icon.clone(), at: icon_at, size: TILE_ICON });
    } else {
        let abbr: String = e.name.chars().take(2).collect();
        ui.line(r, &abbr, bold(14), INK, Align::Middle);
    }

    // Crisp status indicators
    if is_shown {
        ui.rect([r[0] + 14.0, r[1] + r[3] - 4.5, r[2] - 28.0, 2.5], 1.25, ESP_GREEN);
    }
    if is_hunted {
        ui.rect([r[0] + r[2] - 11.0, r[1] + 5.0, 6.0, 6.0], 3.0, HUNTED);
    }

    ui.hit(r, hit);
}

fn draw_switch_row(ui: &mut H<'_>, r: Rect, label: &str, on: bool, hit: Hit) {
    let [x, y, w, h] = r;
    let over = ui.hover(r);
    ui.line([x, y, w - 38.0, h], label, medium(13), if over { INK } else { SOFT }, Align::Left);
    ui.switch([x + w - 30.0, y + (h - 18.0) * 0.5], if on { 1.0 } else { 0.0 }, hit);
    ui.hit(r, hit);
}

#[allow(clippy::too_many_arguments)]
fn draw_stepper_row(
    ui: &mut H<'_>,
    r: Rect,
    label: &str,
    value: &str,
    subtitle: &str,
    can_dec: bool,
    can_inc: bool,
    dec_hit: Hit,
    inc_hit: Hit,
) {
    let [x, y, w, _h] = r;
    ui.line([x, y, w, 18.0], label, medium(13), SOFT, Align::Left);

    let sy = y + 22.0;
    let btn_s = 26.0;
    let dec_r = [x, sy, btn_s, btn_s];
    let inc_r = [x + w - btn_s, sy, btn_s, btn_s];
    let mid_r = [x + btn_s + 6.0, sy, (w - 2.0 * btn_s - 12.0).max(60.0), btn_s];

    let dec_over = can_dec && ui.hover(dec_r);
    ui.rect(
        dec_r,
        7.0,
        if !can_dec {
            S2
        } else if dec_over {
            S4
        } else {
            S3
        },
    );
    ui.line(dec_r, "−", bold(15), if can_dec { INK } else { FAINT }, Align::Middle);
    if can_dec {
        ui.hit(dec_r, dec_hit);
    }

    ui.rect(mid_r, 7.0, S2);
    ui.line(mid_r, value, bold(13), INK, Align::Middle);

    let inc_over = can_inc && ui.hover(inc_r);
    ui.rect(
        inc_r,
        7.0,
        if !can_inc {
            S2
        } else if inc_over {
            S4
        } else {
            S3
        },
    );
    ui.line(inc_r, "+", bold(15), if can_inc { INK } else { FAINT }, Align::Middle);
    if can_inc {
        ui.hit(inc_r, inc_hit);
    }

    ui.line([x, sy + btn_s + 5.0, w, 17.0], subtitle, medium(12), DIM, Align::Middle);
}

fn tab_active_count(tab: PickerTab, settings: &super::structures::Settings) -> usize {
    match tab {
        PickerTab::Hunt => settings.hunted.0.len(),
        PickerTab::Esp(t) => settings.shown.0.union(&settings.hunted.0).filter(|id| Tab::of(id) == t).count(),
    }
}

fn entry_subtitle(e: &Entry, tab: Tab) -> String {
    if let Some(k) = structure_kind(&e.id) {
        let dim = match STRUCTURES[k].dimension {
            OVERWORLD => "Overworld",
            NETHER => "Nether",
            END => "End",
            d => d,
        };
        if is_biome_kind(k) { format!("{dim} · Biome") } else { format!("{dim} · Structure") }
    } else if let Some(book_id) = e.id.strip_prefix(BOOK_PREFIX) {
        let places: Vec<String> = [OVERWORLD, NETHER]
            .into_iter()
            .flat_map(|d| book_kinds([book_id], d))
            .map(|k| structure_label(STRUCTURES[k].key))
            .collect();
        let prefix = if CHEST_ONLY_BOOKS.contains(&book_id) { "Chest only" } else { "Loot chests" };
        if places.is_empty() {
            "Loot chest book".to_owned()
        } else if places.len() <= 2 {
            format!("{prefix} · {}", places.join(", "))
        } else {
            format!("{prefix} · {} structures", places.len())
        }
    } else if let Some(item_id) = e.id.strip_prefix(ITEM_PREFIX) {
        if chest_item(item_id).is_some() {
            "Structure loot chests + ground drops".to_owned()
        } else {
            "Ground drops in loaded chunks".to_owned()
        }
    } else if tab == Tab::Blocks {
        if e.id.starts_with("spawner:") {
            "Dungeon / Trial Spawner (seed + loaded)".to_owned()
        } else {
            "Loaded chunks + world seed prediction".to_owned()
        }
    } else if e.id.starts_with(PLAYER_PREFIX) {
        "Online player".to_owned()
    } else {
        "Loaded entity".to_owned()
    }
}

fn empty_catalog_msg(catalog_empty: bool, only_chosen: bool) -> &'static str {
    if catalog_empty {
        "Join a world to populate catalogs."
    } else if only_chosen {
        "Nothing chosen in this tab yet."
    } else {
        "No matching entries."
    }
}

fn find_entry<'a>(state: &'a SeedEspState, id: &str) -> Option<&'a Entry> {
    let tab = Tab::of(id);
    state.catalogs[tab.index()].iter().find(|e| e.id == id)
}

fn strip_prefixes(id: &str) -> &str {
    let s = id
        .strip_prefix("block:")
        .or_else(|| id.strip_prefix("item:"))
        .or_else(|| id.strip_prefix("book:"))
        .or_else(|| id.strip_prefix("structure:"))
        .or_else(|| id.strip_prefix("spawner:"))
        .or_else(|| id.strip_prefix("player:"))
        .unwrap_or(id);
    s.strip_prefix("minecraft:").unwrap_or(s)
}

fn pretty_entry_id(id: &str) -> String {
    let bare = strip_prefixes(id);
    bare.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => format!("{}{}", f.to_uppercase(), c.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn now_ms_approx() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::tests::ctx;
    use crate::seed_esp::structures::{
        BLOCK_PREFIX, ENCHANTED_BOOK, ENCHANTMENTS, mob_catalog, structure_catalog, thing_catalog,
    };

    fn sample_state() -> SeedEspState {
        let mut st = SeedEspState::default();
        st.seed = Some(123456789);
        st.catalogs[Tab::Structures.index()] = structure_catalog(false, |k| structure_label(STRUCTURES[k].key));
        st.catalogs[Tab::Biomes.index()] = structure_catalog(true, |k| structure_label(STRUCTURES[k].key));
        st.catalogs[Tab::Blocks.index()] = thing_catalog(
            [
                ("minecraft:diamond_ore".into(), "Diamond Ore".into()),
                ("minecraft:ancient_debris".into(), "Ancient Debris".into()),
            ]
            .into_iter(),
            BLOCK_PREFIX,
            "",
        );
        st.catalogs[Tab::Mobs.index()] = mob_catalog(
            vec![("minecraft:zombie".into(), "Zombie".into(), "monster".into())],
            &[("AlexPlayer".into(), "skins/abc".into())],
            "All mobs",
            "Players",
        );
        st.catalogs[Tab::Books.index()] = ENCHANTMENTS
            .iter()
            .map(|e| Entry {
                id: format!("{BOOK_PREFIX}{e}"),
                name: pretty_entry_id(e),
                icon: ENCHANTED_BOOK.into(),
                face: None,
            })
            .collect();
        st
    }

    #[test]
    fn sticky_inspector_does_not_flicker_across_gaps() {
        let state = sample_state();
        let mut picker = SeedEspPicker::new();
        picker.tab = PickerTab::Esp(Tab::Blocks);

        // First frame to discover where the first tile sits
        let _ = picker.frame(&ctx([0.0, 0.0]), &state);
        let first_tile = picker.hits.iter().find(|(_, h)| *h == Hit::Entry(0)).expect("tile 0").0;
        let center = [first_tile[0] + first_tile[2] * 0.5, first_tile[1] + first_tile[3] * 0.5];

        // Hover over tile 0 -> inspector captures it
        let _ = picker.frame(&ctx(center), &state);
        assert_eq!(picker.inspected.as_ref().map(|i| i.id.as_str()), Some("block:minecraft:diamond_ore"));

        // Move pointer into empty gap outside tiles -> inspector stays sticky (no flicker)
        let _ = picker.frame(&ctx([10.0, 10.0]), &state);
        assert_eq!(picker.inspected.as_ref().map(|i| i.id.as_str()), Some("block:minecraft:diamond_ore"));
    }

    #[test]
    fn range_stepper_steps_between_64_and_384_blocks() {
        let mut state = sample_state();
        let mut picker = SeedEspPicker::new();
        picker.tab = PickerTab::Esp(Tab::Blocks);
        assert_eq!(state.settings_ref().range, 8);

        let _ = picker.frame(&ctx([0.0, 0.0]), &state);
        let inc = picker.hits.iter().find(|(_, h)| *h == Hit::RangeInc).expect("range inc").0;
        let pt = [inc[0] + inc[2] * 0.5, inc[1] + inc[3] * 0.5];
        let _ = picker.press(pt, 0, &mut state);
        assert_eq!(state.settings_ref().range, 12);

        let _ = picker.frame(&ctx([0.0, 0.0]), &state);
        let dec = picker.hits.iter().find(|(_, h)| *h == Hit::RangeDec).expect("range dec").0;
        let dpt = [dec[0] + dec[2] * 0.5, dec[1] + dec[3] * 0.5];
        let _ = picker.press(dpt, 0, &mut state);
        assert_eq!(state.settings_ref().range, 8);
    }

    #[test]
    fn player_entries_keep_username_for_live_skin_lookup() {
        let state = sample_state();
        let mobs = &state.catalogs[Tab::Mobs.index()];
        let player = mobs.iter().find(|e| e.id == "player:alexplayer").expect("player entry");
        assert_eq!(player.face.as_deref(), Some("AlexPlayer"));
    }
}
