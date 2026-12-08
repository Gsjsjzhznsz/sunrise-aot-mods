//! Jade's config screens: HomeConfigScreen, WailaConfigScreen, PluginsConfigScreen, ProfileConfigScreen and
//! PinScreen, as the mod's own screen over the world (`mod_screen_open`).
//!
//! The three option screens are BaseOptionsScreen: the search box over the navigation column (OptionsNav) on the left,
//! the scrolling list (OptionsList, as cards on Plugin Settings) on the right, Save & Quit and Cancel under it. Both
//! the list and the column are Jade's own widgets (`config_list.rs`) that own the rows' controls
//! (`config_widgets.rs`). The changes are staged as Java keeps them in memory: the overlay and the preview read them
//! at once, Save & Quit writes them, Cancel and Escape read the file again and put the key binds back.
//!
//! Widgets are only mounted from hooks that hold the screen's widget table, so a widget's callback records what to
//! redraw (`Dirty`) and `tick` rebuilds the page. Escape and the key being bound go through `screen_key_pressed_pre`
//! (`key_pressed`) so they never close the screen by accident.
//!
//! Its words are the jar's language files (shipped in assets), keys named beside each use.
use crate::client;
use crate::config_list::{Entry, Look, NAV_W, OptionsList, OptionsNav, shared};
use crate::config_widgets::{Backdrop, Btn, Choice, Control, Edit, Slide, click_sound, draw_button};
use crate::gfx::{self, Gfx, colored};
use crate::opts::{self, ID, tr};
use crate::overlay;
use crate::theme;
use mod_api::client::widgets::{
    Button, MultiLineTextWidget, ScreenWidget, ScreenWidgetId, ScreenWidgets, StringWidget, WidgetNarration,
    WidgetTooltip,
};
use mod_api::*;
use std::cell::{Cell, RefCell};

/// OptionsList.OPTION_ON and OPTION_OFF.
const ON_COLOR: u32 = 0xB9_F6CA;
const OFF_COLOR: u32 = 0xFF_8A80;
/// ChatFormatting.RED.
const DANGER: u32 = 0xFFFF_5555;
const WHITE: u32 = 0xFFFF_FFFF;
/// BaseOptionsScreen's Save & Quit colour (-4589878).
const SAVE_COLOR: u32 = 0xB9_F6CA;
/// ProfileEntry's active colour (-171) and the edit box's usual one (-2039584).
const ACTIVE_PROFILE: u32 = 0xFFFF_FF55;
const PROFILE_TEXT: u32 = 0xFFE0_E0E0;
const ESCAPE: &str = "key.keyboard.escape";

/// Slider aligners: WailaConfigScreen's reach (halves), IntConfigEntry's (whole numbers), none.
fn halves(f: f64) -> f64 {
    (f * 2.0).floor() / 2.0
}
fn whole(f: f64) -> f64 {
    f.round()
}
fn same(f: f64) -> f64 {
    f
}

/// What a page is made of, in WailaConfigScreen's and PluginsConfigScreen's order.
#[derive(Clone, Copy)]
pub(crate) enum PageItem {
    /// A section, by its title's language key.
    Head(&'static str),
    Danger(&'static str),
    /// An option, how deep under the one above it (OptionValue.parent).
    Opt(&'static str, u8),
    /// A slider (SliderOptionValue): depth, least, most (as shown), aligner, and whether it is kept in percent and
    /// shown as 0 to 1.
    Slider(&'static str, u8, f64, f64, fn(f64) -> f64, bool),
    /// A whole number typed in (InputOptionValue with `INTEGER` and its range): depth, least, most.
    Input(&'static str, u8, i64, i64),
    /// One of JadeKeys, by name.
    Key(&'static str),
    Adjust,
    Reload,
    Reset,
}
use PageItem::{Adjust, Danger, Head, Input, Key, Opt, Reload, Reset, Slider};

/// WailaConfigScreen.createOptions. The options this port keeps that Java's screen doesn't show are in their sections:
/// no setting is left without a row.
const MOD_PAGE: &[PageItem] = &[
    Head("config.jade.general"),
    Opt("debug_mode", 0),
    Opt("display_tooltip", 0),
    Opt("display_entities", 0),
    Opt("display_bosses", 1),
    Opt("display_blocks", 0),
    Opt("display_fluids", 1),
    Opt("builtin_camouflage", 1),
    Opt("display_mode", 0),
    Opt("item_mod_name", 0),
    Opt("hide_from_guis", 0),
    Opt("hide_from_tab_list", 0),
    Opt("boss_bar_overlap", 0),
    Slider("reach_distance", 0, 0.0, 20.0, halves, false),
    Opt("perspective_mode", 0),
    Head("config.jade.overlay"),
    Adjust,
    Opt("overlay_x", 1),
    Opt("position", 1),
    Opt("overlay_theme", 0),
    Opt("theme_style", 1),
    Slider("overlay_alpha", 0, 0.0, 1.0, same, true),
    Slider("scale", 0, 0.2, 2.0, same, false),
    Opt("display_item", 0),
    Opt("animation", 0),
    Head("config.jade.key_binds"),
    Key("config"),
    Key("show_overlay"),
    Key("toggle_liquid"),
    Key("show_recipes"),
    Key("show_uses"),
    Key("narrate"),
    Key("show_details"),
    Head("config.jade.accessibility"),
    Opt("accessibility_plugin", 0),
    Opt("tts_mode", 0),
    Opt("narrate_keys", 0),
    Opt("always_list_mode", 0),
    Slider("text_background_opacity", 0, 0.0, 1.0, same, true),
    Opt("flip_main_hand", 0),
    Danger("config.jade.danger_zone"),
    Reload,
    Reset,
];

/// The plugin options of Jade's own plugins, by WailaClientRegistration's categories. The kinds and ranges are
/// VanillaPlugin's `addConfig`s (a slider where Java passes `true`, else a box to type in).
const PLUGIN_PAGE: &[PageItem] = &[
    Head("config.jade.plugin_jade"),
    Opt("object_name", 0),
    Opt("mod_name", 0),
    Opt("mod_name_smaller", 1),
    Opt("mod_name_translated", 1),
    Opt("distance", 0),
    Opt("coordinates", 0),
    Opt("coordinates_rel", 1),
    Opt("block_face", 0),
    Opt("registry_name", 0),
    Opt("registry_special", 1),
    Opt("block_states", 0),
    Opt("block_properties", 0),
    Opt("loot_table", 0),
    Head("config.jade.plugin_minecraft.entity"),
    Opt("entity_health", 0),
    Input("health_max", 1, 0, 200),
    Input("health_per_line", 1, 5, 40),
    Opt("health_fractions", 1),
    Opt("entity_armor", 0),
    Input("armor_max", 1, 0, 200),
    Opt("entity_stats", 0),
    Opt("potion_effects", 0),
    Input("effects_limit", 1, 1, 99),
    Opt("item_frame", 0),
    Opt("container_entity", 0),
    Opt("mob_growth", 0),
    Opt("mob_breeding", 0),
    Opt("armor_stand", 0),
    Opt("painting", 0),
    Opt("next_entity_drop", 0),
    Opt("animal_owner", 0),
    Opt("sulfur_cube", 0),
    Opt("villager_profession", 0),
    Opt("villager_restock", 0),
    Opt("zombie_villager", 0),
    Opt("pet_armor", 0),
    Opt("pet_armor_mode", 1),
    Opt("item_tooltip", 0),
    Head("config.jade.plugin_minecraft.block"),
    Opt("breaking_progress", 0),
    Opt("harvest_tool", 0),
    Opt("harvest_new_line", 1),
    Opt("harvest_effective", 1),
    Opt("harvest_unbreakable", 1),
    Opt("harvest_creative", 1),
    Opt("brewing_stand", 0),
    Opt("tnt_stability", 0),
    Opt("beehive", 0),
    Opt("note_block", 0),
    Opt("command_block", 0),
    Opt("enchantment_power", 0),
    Opt("total_enchantment_power", 0),
    Opt("player_head", 0),
    Opt("item_storage", 0),
    Input("storage_detailed", 1, 0, 54),
    Input("storage_normal", 1, 0, 54),
    Slider("storage_names", 1, 0.0, 9.0, whole, false),
    Slider("storage_per_line", 1, 3.0, 27.0, whole, false),
    Opt("storage_sort", 1),
    Opt("energy_storage", 0),
    Opt("energy_detailed", 1),
    Opt("energy_style", 1),
    Opt("fluid_storage", 0),
    Opt("fluid_detailed", 1),
    Opt("fluid_style", 1),
    Opt("lectern", 0),
    Opt("furnace", 0),
    Opt("mob_spawner", 0),
    Opt("crop_progress", 0),
    Opt("redstone", 0),
    Opt("jukebox", 0),
    Opt("shelf", 0),
    Opt("waxed", 0),
];

/// `getConfigListView`: the access providers only with the Accessibility Plugin on.
const ACCESS_PAGE: &[PageItem] = &[
    Head("config.jade.plugin_jade_access"),
    Opt("access_sign", 0),
    Opt("access_block", 0),
    Opt("access_entity", 0),
    Opt("access_variant", 0),
    Opt("access_held", 0),
    Opt("access_npc", 0),
];

/// The cards' icons: the item each of Jade's providers shows (`IJadeProvider`'s icon in PluginsConfigScreen).
fn icon_of(key: &str) -> Option<&'static str> {
    Some(match key {
        "object_name" | "mod_name" | "registry_name" | "access_npc" => "minecraft:name_tag",
        "distance" => "minecraft:spyglass",
        "coordinates" | "block_face" => "minecraft:compass",
        "block_states" => "minecraft:debug_stick",
        "block_properties" => "minecraft:comparator",
        "loot_table" | "item_storage" => "minecraft:chest",
        "entity_health" => "minecraft:golden_apple",
        "entity_armor" => "minecraft:iron_chestplate",
        "entity_stats" => "minecraft:saddle",
        "potion_effects" => "minecraft:potion",
        "item_frame" => "minecraft:item_frame",
        "mob_growth" | "mob_breeding" | "crop_progress" => "minecraft:wheat",
        "armor_stand" => "minecraft:armor_stand",
        "painting" => "minecraft:painting",
        "next_entity_drop" => "minecraft:egg",
        "animal_owner" => "minecraft:lead",
        "sulfur_cube" => "minecraft:sulfur",
        "villager_profession" | "villager_restock" => "minecraft:emerald",
        "zombie_villager" => "minecraft:rotten_flesh",
        "pet_armor" => "minecraft:wolf_armor",
        "item_tooltip" => "minecraft:paper",
        "breaking_progress" => "minecraft:iron_pickaxe",
        "harvest_tool" => "minecraft:diamond_pickaxe",
        "brewing_stand" => "minecraft:brewing_stand",
        "tnt_stability" => "minecraft:tnt",
        "beehive" => "minecraft:beehive",
        "note_block" => "minecraft:note_block",
        "command_block" => "minecraft:command_block",
        "enchantment_power" | "total_enchantment_power" => "minecraft:enchanting_table",
        "player_head" => "minecraft:player_head",
        "energy_storage" => "minecraft:redstone_block",
        "fluid_storage" => "minecraft:water_bucket",
        "lectern" => "minecraft:lectern",
        "furnace" => "minecraft:furnace",
        "mob_spawner" => "minecraft:spawner",
        "redstone" => "minecraft:redstone",
        "jukebox" => "minecraft:jukebox",
        "shelf" => "minecraft:chiseled_bookshelf",
        "waxed" => "minecraft:honeycomb",
        "access_sign" => "minecraft:oak_sign",
        "access_block" | "access_entity" => "minecraft:book",
        "access_variant" => "minecraft:blue_egg",
        "access_held" => "minecraft:diamond_sword",
        _ => return None,
    })
}

/// The option's `_desc` and `_extra_msg` (`gamerule.*.description` for the one that is a game rule in Java).
fn help(game: &dyn ClientHost, key: &str) -> (String, String) {
    let Some(lang) = opts::option_lang_key(key) else {
        return Default::default();
    };
    let desc = if lang.starts_with("gamerule.") {
        format!("{lang}.description")
    } else {
        format!("{lang}_desc")
    };
    (tr(game, &desc, ""), tr(game, &format!("{lang}_extra_msg"), ""))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Page {
    Home,
    Mod,
    Plugins,
    Profiles,
}

/// What ConfirmScreen asks.
#[derive(Clone, Copy, PartialEq)]
enum Confirm {
    Reset,
    SaveProfile(usize),
}

/// What a widget's callback leaves for `tick` to rebuild, the later the more.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
enum Dirty {
    None,
    /// The list (its rows built again).
    Body,
    /// The whole page (another page, a dialog, the position adjuster).
    All,
    /// The screen goes.
    Close,
}

impl Dirty {
    fn max_with(self, other: Dirty) -> Dirty {
        if other > self { other } else { self }
    }
}

struct Ui {
    page: Page,
    /// The window in GUI pixels, as last initialised.
    size: [f32; 2],
    /// History.previewOverlay.
    preview: bool,
    /// PreviewOptionsScreen.adjustingPosition.
    adjusting: bool,
    /// The Grass Block shown while adjusting with nothing looked at.
    sample: Option<overlay::BuiltBox>,
    confirm: Option<Confirm>,
    /// The list's widgets, which `Dirty::Body` replaces.
    body: Vec<ScreenWidgetId>,
    dirty: Dirty,
    /// JadeClient.recoverKeysAction: Jade's key binds as the option screen found them, for Cancel.
    keys: Vec<Option<(String, u32)>>,
    /// PinScreen.
    pin: bool,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    /// `/jadec pin` asked, for the next tick.
    static PIN_ASKED: Cell<bool> = const { Cell::new(false) };
}

fn with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with_borrow_mut(|u| u.as_mut().map(f))
}

fn mark(dirty: Dirty) {
    with_ui(|ui| ui.dirty = ui.dirty.max_with(dirty));
}

fn hit([x, y, w, h]: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    mx >= x && mx < x + w && my >= y && my < y + h
}

/// A page with the preview is up, where `hud` can build the box for it (PreviewOptionsScreen).
pub fn wants_box() -> bool {
    UI.with_borrow(|u| u.as_ref().is_some_and(|ui| !ui.pin && matches!(ui.page, Page::Mod | Page::Plugins)))
}

/// PinScreen is up: the pinned box shows even with Hide from GUIs.
pub fn pinned() -> bool {
    UI.with_borrow(|u| u.as_ref().is_some_and(|ui| ui.pin))
}

fn new_ui(game: &dyn ClientHost) -> Ui {
    Ui {
        page: Page::Home,
        size: [0.0; 2],
        preview: opts::opt(game, "preview_overlay") != "false",
        adjusting: false,
        sample: None,
        confirm: None,
        body: Vec::new(),
        dirty: Dirty::None,
        keys: Vec::new(),
        pin: false,
    }
}

/// The list's shared state as a fresh screen has it.
fn reset_shared() {
    shared(|s| *s = Default::default());
}

/// `/jadec config` and Jade's Open Config key: HomeConfigScreen over the world. Nothing where the game won't open it.
pub fn open(game: &mut dyn ClientHost) {
    open_from_mods_screen(game);
    if !game.mod_screen_open(ID) {
        UI.with_borrow_mut(|u| *u = None);
    }
}

/// Options › Mods' Config button: the game opens Jade's mod screen itself, so this only readies the screens' state
/// (HomeConfigScreen) for it.
pub fn open_from_mods_screen(game: &dyn ClientHost) {
    let ui = new_ui(game);
    reset_shared();
    UI.with_borrow_mut(|u| *u = Some(ui));
}

/// `/jadec pin` (JadeClientCommand): PinScreen at the next tick.
pub fn request_pin() {
    PIN_ASKED.with(|p| p.set(true));
}

fn open_pin(game: &mut dyn ClientHost) {
    // The box freezes on what is looked at now.
    overlay::with(|c| {
        c.pinned = None;
        c.pin_requested = true;
    });
    let mut ui = new_ui(game);
    ui.pin = true;
    UI.with_borrow_mut(|u| *u = Some(ui));
    if !game.mod_screen_open(ID) {
        UI.with_borrow_mut(|u| *u = None);
        unpin();
    }
}

fn unpin() {
    overlay::with(|c| {
        c.pinned = None;
        c.pin_requested = false;
    });
}

/// `client_tick_post`: what the widgets' callbacks left to do, and the screen's end when something else took its
/// place.
pub fn tick(game: &mut dyn ClientHost) {
    if PIN_ASKED.with(|p| p.replace(false)) {
        open_pin(game);
    }
    if UI.with_borrow(|u| u.is_none()) {
        return;
    }
    if game.mod_screen() != Some(ID) {
        finish();
        return;
    }
    let dirty = with_ui(|ui| std::mem::replace(&mut ui.dirty, Dirty::None)).unwrap_or(Dirty::None);
    match dirty {
        Dirty::None => {}
        Dirty::Close => {
            finish();
            game.mod_screen_close(ID);
        }
        Dirty::Body | Dirty::All => rebuild(game, dirty),
    }
}

/// The screen went: an option screen's changes stay in memory unwritten (as Java's), a pinned box goes.
fn finish() {
    let ui = UI.with_borrow_mut(|u| u.take());
    if let Some(ui) = ui {
        if ui.page != Page::Home {
            opts::end_edit();
        }
        if ui.pin {
            unpin();
        }
    }
    reset_shared();
}

/// `screen_init_post`: the widgets of the page the screen is on, again after a resize.
pub fn init(game: &dyn ClientHost, size: [f32; 2], widgets: &mut dyn ScreenWidgets) {
    let layout = UI.with_borrow_mut(|u| {
        let ui = u.get_or_insert_with(|| new_ui(game));
        ui.size = size;
        ui.dirty = Dirty::None;
        layout(game, ui)
    });
    mount(widgets, layout.chrome);
    let body = mount(widgets, layout.body);
    with_ui(|ui| ui.body = body);
}

/// A page rebuilt from `tick`: its list alone, or everything.
fn rebuild(game: &mut dyn ClientHost, dirty: Dirty) {
    let Some((layout, old)) = with_ui(|ui| (layout(&*game, ui), std::mem::take(&mut ui.body))) else {
        return;
    };
    let Some(widgets) = game.screen_widgets() else {
        return;
    };
    let body = if dirty == Dirty::Body {
        for id in old {
            widgets.remove(id);
        }
        mount(widgets, layout.body)
    } else {
        widgets.clear();
        mount(widgets, layout.chrome);
        mount(widgets, layout.body)
    };
    with_ui(|ui| ui.body = body);
}

/// `screen_key_pressed_pre` on Jade's screen: the key being bound (Escape unbinds), Escape back one screen
/// (`onClose`, with the canceller), Ctrl+C on PinScreen. True when the key was taken.
pub fn key_pressed(host: &mut dyn ClientHost, key: &str, modifiers: u32) -> bool {
    if UI.with_borrow(|u| u.is_none()) {
        return false;
    }
    // OptionsList.keyPressed: the key waited for, Escape for none.
    if let Some(k) = shared(|s| s.selecting.take()) {
        let name = client::KEYS[k][0].replace('.', "_");
        if key == ESCAPE {
            crate::keys::set_key(&name, "key.keyboard.unknown", 0);
        } else {
            // A modifier pressed alone is the key, not held with itself.
            let own = match key {
                "key.keyboard.left.shift" | "key.keyboard.right.shift" => 1,
                "key.keyboard.left.control" | "key.keyboard.right.control" => 2,
                "key.keyboard.left.alt" | "key.keyboard.right.alt" => 4,
                _ => 0,
            };
            crate::keys::set_key(&name, key, modifiers & 7 & !own);
        }
        return true;
    }
    let Some((pin, adjusting, confirm, page)) = with_ui(|ui| (ui.pin, ui.adjusting, ui.confirm.is_some(), ui.page))
    else {
        return false;
    };
    if pin {
        if modifiers & 2 != 0 && key == "key.keyboard.c" {
            copy_pinned(host);
            return true;
        }
        return false;
    }
    if key != ESCAPE {
        return false;
    }
    if adjusting {
        exit_adjusting(&*host);
    } else if confirm {
        // ConfirmScreen: Escape answers no.
        with_ui(|ui| {
            ui.confirm = None;
            ui.dirty = Dirty::All;
        });
    } else if page != Page::Home {
        cancel(&*host);
    } else {
        // HomeConfigScreen: back to where it came from, as the game closes it.
        return false;
    }
    true
}

/// PinScreen's Ctrl+C: the pinned box's text to the clipboard.
fn copy_pinned(host: &mut dyn ClientHost) {
    let Some(seen) = overlay::with(|c| c.pinned.clone()) else {
        return;
    };
    let Some(built) = overlay::build(&*host, &seen) else {
        return;
    };
    let text = overlay::spoken(&built);
    if text.is_empty() {
        return;
    }
    let _ = host.set_clipboard_text(&text);
    let _ = host.play_local_sound(&SoundPlay::ui("minecraft:entity.experience_orb.pickup"), 0);
}

/// An option screen entered from HomeConfigScreen: its own search and scroll, its changes staged, the key binds noted.
fn enter(game: &dyn ClientHost, page: Page) {
    reset_shared();
    opts::begin_edit();
    let keys = client::KEYS
        .iter()
        .map(|k| crate::keys::binding(game, &k[0].replace('.', "_")).map(|(key, m)| (key, m.bits)))
        .collect();
    with_ui(|ui| {
        ui.page = page;
        ui.keys = keys;
        ui.confirm = None;
        ui.adjusting = false;
        ui.dirty = Dirty::All;
    });
}

/// `setScreen(parent)` from an option screen.
fn back_home() {
    reset_shared();
    with_ui(|ui| {
        ui.page = Page::Home;
        ui.keys.clear();
        ui.confirm = None;
        ui.adjusting = false;
        ui.sample = None;
        ui.dirty = Dirty::All;
    });
}

/// Save & Quit: refused while an input is invalid (its row focused and shown), else the saver and back.
fn save(game: &dyn ClientHost) {
    if shared(|s| {
        let invalid = s.invalid.is_some();
        if invalid {
            s.focus_invalid = true;
        }
        invalid
    }) {
        return;
    }
    opts::save_edits(game);
    back_home();
}

/// Cancel and Escape (`onClose`): the canceller (the file read again, the key binds put back) and back.
fn cancel(_game: &dyn ClientHost) {
    opts::cancel_edits();
    let keys = with_ui(|ui| std::mem::take(&mut ui.keys)).unwrap_or_default();
    for (k, was) in client::KEYS.iter().zip(keys) {
        if let Some((key, mods)) = was {
            crate::keys::set_key(&k[0].replace('.', "_"), &key, mods);
        }
    }
    back_home();
}

/// A widget to mount. The large ones are boxed.
enum Item {
    Button(Box<Button>),
    Widget(Box<dyn ScreenWidget>),
}

fn widget(w: impl ScreenWidget) -> Item {
    Item::Widget(Box::new(w))
}

fn mount(widgets: &mut dyn ScreenWidgets, items: Vec<Item>) -> Vec<ScreenWidgetId> {
    items
        .into_iter()
        .map(|item| match item {
            Item::Button(b) => widgets.add_button(*b),
            Item::Widget(w) => widgets.add_widget(w),
        })
        .collect()
}

/// What a page puts on the screen: the controls that stay, and the list.
struct Layout {
    chrome: Vec<Item>,
    body: Vec<Item>,
}

/// A bare line of text, centred in `rect`.
fn centered(rect: [f32; 4], text: Text, color: u32) -> Item {
    widget(StringWidget::new(rect, text).centered(true).color(color))
}

fn layout(game: &dyn ClientHost, ui: &Ui) -> Layout {
    let mut out = Layout {
        chrome: Vec::new(),
        body: Vec::new(),
    };
    if ui.pin {
        // PinScreen: nothing but the box.
    } else if let Some(confirm) = ui.confirm {
        confirm_items(game, ui, confirm, &mut out.chrome);
    } else if ui.adjusting {
        out.chrome.push(widget(Preview::new(true, ui.size)));
    } else if ui.page == Page::Home {
        home_items(game, ui.size, &mut out.chrome);
    } else {
        list_items(game, ui, &mut out);
    }
    out
}

/// HomeConfigScreen.
fn home_items(game: &dyn ClientHost, [w, h]: [f32; 2], out: &mut Vec<Item>) {
    let (cx, mid) = ((w / 2.0).floor(), (h / 2.0).floor());
    let line = |text: String, y: f32| {
        widget(
            StringWidget::new([0.0, y, w, 12.0], gfx::rich(&text))
                .centered(true)
                .color(0xFFE0_E0E0),
        )
    };
    out.push(line(
        format!("§f{}", tr(game, "gui.jade.configuration", "Jade Configuration")),
        mid - 62.0,
    ));
    out.push(line(
        tr(game, "gui.jade.configuration.desc1", "a §fUI enhancement§r mod that"),
        mid - 44.0,
    ));
    out.push(line(
        tr(
            game,
            "gui.jade.configuration.desc2",
            "§fdisplays information§r about what §fyou are looking at§r.",
        ),
        mid - 32.0,
    ));
    let wide = 110.0f32.min((w / 2.0 - 40.0).max(60.0));
    for (rect, lang, fallback, page) in [
        ([cx - 5.0 - wide, mid - 10.0, wide, 20.0], "gui.jade.jade_settings", "Mod Settings", Page::Mod),
        ([cx + 5.0, mid - 10.0, wide, 20.0], "gui.jade.plugin_settings", "Plugin Settings", Page::Plugins),
        (
            [cx - 5.0 - wide, mid + 14.0, 2.0 * wide + 10.0, 20.0],
            "gui.jade.profile_settings",
            "Configuration Profile Settings",
            Page::Profiles,
        ),
    ] {
        out.push(Item::Button(Box::new(Button::new(
            rect,
            Text::literal(tr(game, lang, fallback)),
            move |_, host| enter(&*host, page),
        ))));
    }
    out.push(Item::Button(Box::new(Button::new(
        [cx - 50.0, mid + 38.0, 100.0, 20.0],
        Text::literal(tr(game, "gui.done", "Done")),
        |_, _| mark(Dirty::Close),
    ))));
    out.push(line(
        tr(game, "gui.jade.by", "Made with %s by Snownee").replace("%s", "§c\u{2764}§r"),
        h - 18.0,
    ));
}

/// ConfirmScreen.
fn confirm_items(game: &dyn ClientHost, ui: &Ui, confirm: Confirm, out: &mut Vec<Item>) {
    let [w, h] = ui.size;
    let (cx, cy) = ((w / 2.0).floor(), (h / 2.0).floor());
    let (title, message, yes) = match confirm {
        Confirm::Reset => (
            tr(game, "config.jade.reset_settings", "Reset Settings"),
            tr(
                game,
                "config.jade.reset_settings.confirm",
                "Are you sure you wish to reset settings?",
            ),
            tr(game, "controls.reset", "Reset"),
        ),
        Confirm::SaveProfile(i) => (
            tr(game, "gui.jade.save_profile.title", "Save as Profile"),
            tr(
                game,
                "gui.jade.save_profile.message",
                "By continuing, you will save the current settings as profile %s. This will overwrite the existing profile. (Key binds will not be saved)",
            )
            .replace("%s", &profile_title(game, i)),
            tr(game, "gui.continue", "Continue"),
        ),
    };
    out.push(centered([0.0, cy - 44.0, w, 12.0], Text::literal(title), WHITE));
    let text_w = w.min(320.0) - 20.0;
    out.push(widget(
        MultiLineTextWidget::new(
            [((w - text_w) / 2.0).floor(), cy - 24.0, text_w, 40.0],
            Text::literal(message),
        )
        .centered(true),
    ));
    out.push(Item::Button(Box::new(Button::new(
        [cx - 105.0, cy + 24.0, 100.0, 20.0],
        Text::literal(yes),
        move |_, host| {
            match confirm {
                // WailaConfigScreen's reset: Jade's key binds and Jade.resetConfig, then the screen again scrolled to
                // its end.
                Confirm::Reset => {
                    for k in client::KEYS {
                        crate::keys::reset_key(&k[0].replace('.', "_"));
                    }
                    opts::reset(&*host);
                    shared(|s| s.scroll = f32::MAX);
                }
                Confirm::SaveProfile(i) => opts::save_profile(&*host, &i.to_string()),
            }
            with_ui(|ui| {
                ui.confirm = None;
                ui.dirty = Dirty::All;
            });
        },
    ))));
    out.push(Item::Button(Box::new(Button::new(
        [cx + 5.0, cy + 24.0, 100.0, 20.0],
        Text::literal(tr(game, "gui.cancel", "Cancel")),
        |_, _| {
            with_ui(|ui| {
                ui.confirm = None;
                ui.dirty = Dirty::All;
            });
        },
    ))));
}

/// `OPTION_ON` and `OPTION_OFF`.
fn on_off(game: &dyn ClientHost, on: bool) -> Text {
    if on {
        colored(tr(game, "options.on", "On"), ON_COLOR)
    } else {
        colored(tr(game, "options.off", "Off"), OFF_COLOR)
    }
}

/// Save & Quit: says why it won't save while an input is invalid.
struct SaveButton {
    btn: Btn,
    invalid: WidgetTooltip,
}

impl ScreenWidget for SaveButton {
    fn bounds(&self) -> [f32; 4] {
        self.btn.bounds()
    }
    fn render(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
        hovered: bool,
        focused: bool,
        partial_tick: f32,
    ) {
        self.btn.render(host, draw, mouse, hovered, focused, partial_tick);
    }
    fn mouse_clicked(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        modifiers: u32,
        double_click: bool,
    ) -> bool {
        self.btn.mouse_clicked(host, mouse, button, modifiers, double_click)
    }
    fn key_pressed(&mut self, host: &mut dyn ClientHost, key: &str, repeat: bool, modifiers: u32) -> bool {
        self.btn.key_pressed(host, key, repeat, modifiers)
    }
    fn tooltip(&self) -> Option<WidgetTooltip> {
        // BaseOptionsScreen.updateSaveState.
        shared(|s| s.invalid.is_some()).then(|| self.invalid.clone())
    }
    fn narration(&self, mouse: [f32; 2]) -> Option<WidgetNarration> {
        self.btn.narration(mouse)
    }
}

/// BaseOptionsScreen.init: the search box and the column on the left, the list right of them, the buttons under it.
fn list_items(game: &dyn ClientHost, ui: &Ui, out: &mut Layout) {
    let [w, h] = ui.size;
    let in_world = game.local_player().is_some();
    // The search box: NotUglyEditBox on `jade:search_box_background`, its text 12 in.
    let search = shared(|s| s.search.clone());
    let mut field = Edit::new([0.0, 0.0, NAV_W, 18.0], 32, &search).on_change(|text, _| {
        shared(|s| {
            if s.search != text {
                s.search = text.to_owned();
                s.search_gen = s.search_gen.wrapping_add(1);
            }
        });
    });
    field.backdrop = Backdrop::Visible(Some("jade:search_box_background"));
    field.text_x = 12.0;
    field.text_y = 6.0;
    field.inner_w = NAV_W - 12.0 - 18.0;
    field.cross = true;
    field.hint = Some(Text::literal(tr(game, "gui.jade.search.hint", "Search...")));
    out.chrome.push(widget(field));
    out.chrome.push(widget(OptionsNav::new([0.0, 18.0, NAV_W, (h - 32.0 - 18.0).max(0.0)], in_world)));
    let save_x = w - 100.0;
    out.chrome.push(widget(SaveButton {
        btn: Btn::new(
            [save_x, h - 25.0, 90.0, 20.0],
            colored(tr(game, "gui.jade.save_and_quit", "Save & Quit"), SAVE_COLOR),
            |_, host| save(&*host),
        ),
        invalid: WidgetTooltip::new(Text::literal(tr(
            game,
            "gui.jade.invalid_value_cant_save",
            "Invalid value found. Please correct it before saving.",
        ))),
    }));
    out.chrome.push(widget(Btn::new(
        [save_x - 95.0, h - 25.0, 90.0, 20.0],
        Text::literal(tr(game, "gui.cancel", "Cancel")),
        |_, host| cancel(&*host),
    )));
    // PreviewOptionsScreen's Preview button, with a world to show the box in. It runs the saver, as Java's does.
    let previewing = matches!(ui.page, Page::Mod | Page::Plugins);
    if previewing && in_world {
        let label = |game: &dyn ClientHost, on: bool| {
            Text::literal(format!("{}: ", tr(game, "gui.jade.preview", "Preview"))).append(on_off(game, on))
        };
        out.chrome.push(widget(Btn::new(
            [10.0, h - 25.0, 85.0, 20.0],
            label(game, ui.preview),
            move |state, host| {
                let on = with_ui(|ui| {
                    ui.preview = !ui.preview;
                    ui.preview
                })
                .unwrap_or(false);
                opts::set(&*host, "preview_overlay", if on { "true" } else { "false" });
                opts::save_now(&*host);
                state.label = label(&*host, on);
            },
        )));
    }
    let cards = ui.page == Page::Plugins && !opts::on(game, "always_list_mode");
    let entries = build(game, ui.page);
    out.body.push(widget(OptionsList::new(
        [NAV_W, 0.0, (w - NAV_W).max(0.0), (h - 32.0).max(0.0)],
        [w, h],
        cards,
        entries,
        Text::literal(tr(game, "gui.jade.no_results", "No results :(")),
        in_world,
    )));
    if previewing {
        out.body.push(widget(Preview::new(false, ui.size)));
    }
}

fn profile_name(game: &dyn ClientHost, i: usize) -> String {
    // ProfileEntry: the name kept, or Jade.getProfilePreset's.
    let preset = opts::option("profile")
        .and_then(|o| o.values.get(i))
        .map_or("", |(_, l)| *l);
    opts::stored(game, &format!("profile_name_{i}")).unwrap_or_else(|| preset.to_owned())
}

/// ProfileEntry.normalTitle.
fn profile_title(game: &dyn ClientHost, i: usize) -> String {
    let name = profile_name(game, i);
    if name.trim().is_empty() {
        tr(game, &format!("config.jade.profile.{i}"), &format!("#{i}"))
    } else {
        name
    }
}

/// `editIgnoreList`: the folder with the ignore lists (`config/jade`, else `config`) in the desktop's file manager.
fn open_config_folder(host: &mut dyn ClientHost) {
    let result = {
        let host: &dyn ClientHost = &*host;
        let config = host.config_dir();
        match host.open_path(&config.join("jade")) {
            Err(OpenPathError::NotFound) => host.open_path(config),
            other => other,
        }
    };
    if let Err(error) = result {
        let _ = host.chat_line(Text::literal(format!("Jade: could not open the config folder: {error}")));
    }
}

/// JadeClient.registerBuiltInVariables: a description's `${...}` as the keys they name.
fn fill_variables(game: &dyn ClientHost, text: &str) -> String {
    let mut out = text.to_owned();
    for (variable, name) in [("${SHOW_DETAILS}", "show_details"), ("${SHOW_OVERLAY}", "show_overlay")] {
        if out.contains(variable) {
            out = out.replace(variable, &client::key_label(game, name));
        }
    }
    out
}

/// A whole number in `min..=max` (`INTEGER` and the entry's range).
fn int_in(text: &str, min: i64, max: i64) -> Option<i64> {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<i64>().ok().filter(|v| (min..=max).contains(v))
}

/// The buttons of an option whose values aren't a fixed list (the themes, a dragged position): a press steps to the
/// next one, the previous one with Shift.
fn step_button(game: &dyn ClientHost, o: &'static opts::Opt) -> Btn {
    Btn::new(
        [0.0, 0.0, 100.0, 20.0],
        Text::literal(opts::value_label(game, o)),
        move |state, host| {
            let back = host.modifiers().bits & 1 != 0;
            step_option(&*host, o, back);
            state.label = Text::literal(opts::value_label(&*host, o));
        },
    )
}

/// One step of an option's cycle (Shift going back): the theme's and style's over the themes there are, a value
/// between the presets (a slider's, a dragged position) on to the next one up.
fn step_option(game: &dyn ClientHost, o: &opts::Opt, back: bool) {
    match o.key {
        "overlay_theme" => return theme::cycle_main(game, back),
        "theme_style" => return theme::cycle_style(game, back),
        _ => {}
    }
    let value = opts::opt(game, o.key);
    let n = o.values.len();
    let to = match o.values.iter().position(|(v, _)| *v == value) {
        Some(at) if back => (at + n - 1) % n,
        Some(at) => (at + 1) % n,
        None => {
            let now = value.parse::<f64>().unwrap_or(f64::MIN);
            o.values
                .iter()
                .position(|(v, _)| v.parse::<f64>().is_ok_and(|x| x > now))
                .unwrap_or(0)
        }
    };
    opts::set_cycled(game, o.key, o.values[to].0);
}

/// An on/off option's button: a CycleButton in the list, a ToggleButton on a card.
fn toggle(game: &dyn ClientHost, key: &'static str, width: f32) -> Choice {
    let on = opts::on(game, key);
    let mut c = Choice::new(
        [0.0, 0.0, width, 20.0],
        vec![on_off(game, true), on_off(game, false)],
        if on { 0 } else { 1 },
        move |i, host| opts::set_cycled(&*host, key, if i == 0 { "true" } else { "false" }),
    );
    c.toggle = true;
    c
}

/// The theme's button follows the theme.
fn refresh_theme(e: &mut Entry, h: &dyn ClientHost) {
    if let Some(s) = e.slots.first_mut() {
        s.ctl.set_label(Text::literal(theme::main_label(h)));
    }
}

/// The style's button follows the theme, and works when the theme has more than one style.
fn refresh_style(e: &mut Entry, h: &dyn ClientHost) {
    if let Some(s) = e.slots.first_mut() {
        s.ctl.set_label(Text::literal(theme::style_label(h)));
        s.ctl.set_active(theme::style_count(h) > 1);
    }
}

/// ProfileConfigScreen.refresh for the rows that aren't profiles: working only with profiles on.
fn refresh_disabled(e: &mut Entry, h: &dyn ClientHost) {
    e.set_disabled(!opts::on(h, "enable_profiles"));
}

/// ProfileEntry.refresh: the active profile yellow with " (Active)", Use and Save off on it.
fn refresh_profile(e: &mut Entry, h: &dyn ClientHost) {
    let i = e.tag;
    let enabled = opts::on(h, "enable_profiles");
    let current = opts::opt(h, "profile") == i.to_string();
    e.set_disabled(!enabled);
    let title = profile_title(h, i);
    if enabled && current {
        let active = tr(h, "gui.jade.profile.active", " (Active)");
        e.set_title(colored(format!("{title}{active}"), ACTIVE_PROFILE & 0xFF_FFFF));
    } else {
        e.set_title(Text::literal(title));
    }
    for (k, s) in e.slots.iter_mut().enumerate() {
        if k == 0 {
            s.ctl.set_color(if enabled && current { ACTIVE_PROFILE } else { PROFILE_TEXT });
        } else if enabled {
            s.ctl.set_active(!current);
        }
    }
}

/// Builds a page's rows: OptionsList.add, each option under its section or the option above it.
struct Builder<'a> {
    game: &'a dyn ClientHost,
    entries: Vec<Entry>,
    title: Option<usize>,
    /// The last option at each depth.
    last: Vec<usize>,
}

impl Builder<'_> {
    fn add(&mut self, mut e: Entry, depth: u8) -> usize {
        let i = self.entries.len();
        if e.look == Look::Title {
            self.title = Some(i);
            self.last.clear();
        } else {
            let d = usize::from(depth);
            let parent = if d == 0 {
                self.title
            } else {
                self.last.get(d - 1).copied().or(self.title)
            };
            e.parent = parent;
            if let Some(p) = parent {
                self.entries[p].children.push(i);
            }
            e.secondary = parent.is_some() && parent != self.title;
            if e.look == Look::Value && e.secondary {
                e.indent = 12.0 * f32::from(depth);
            }
            self.last.truncate(d);
            self.last.push(i);
        }
        self.entries.push(e);
        i
    }

    fn title(&mut self, text: String, color: u32) {
        let mut e = Entry::new(Look::Title, Text::literal(text.as_str()));
        e.title_color = color;
        e.words = vec![text.to_lowercase()];
        self.add(e, 0);
    }

    /// A row with its title, description and search words.
    fn row(&self, look: Look, label: String, key: &str) -> Entry {
        let (desc, extra) = help(self.game, key);
        let mut e = Entry::new(look, Text::literal(label.as_str()));
        e.words = vec![label.to_lowercase(), key.to_lowercase()];
        if !extra.is_empty() {
            e.words.push(extra.to_lowercase());
        }
        if !desc.is_empty() {
            let desc = fill_variables(self.game, &desc);
            e.words.push(desc.to_lowercase());
            e.desc.push(Text::literal(desc));
        }
        e
    }

    fn option(&mut self, key: &'static str, depth: u8) {
        let game = self.game;
        let Some(o) = opts::option(key) else { return };
        let mut e = self.row(Look::Value, opts::option_label(game, o), key);
        e.icon = icon_of(key);
        let is_bool = o.values.len() == 2 && o.values[0].0 == "true" && o.values[1].0 == "false";
        match key {
            "overlay_theme" => {
                e = e.slot(step_button(game, o), 0.0, true);
                e.refresh = Some(refresh_theme);
            }
            "theme_style" => {
                e = e.slot(step_button(game, o), 0.0, true);
                e.refresh = Some(refresh_style);
            }
            // WailaConfigScreen.editIgnoreList: the switch narrower, the ignore list's button beside it.
            "display_entities" | "display_blocks" => {
                e.inline = true;
                e = e.slot(toggle(game, key, 79.0), 0.0, true).slot(
                    Btn::new([0.0, 0.0, 20.0, 20.0], Text::literal("\u{2630}"), |_, host| {
                        open_config_folder(host)
                    })
                    .tooltip(Some(WidgetTooltip::new(Text::literal(tr(
                        game,
                        "config.jade.edit_ignore_list",
                        "Edit ignore list in Files...",
                    ))))),
                    80.0,
                    true,
                );
            }
            _ if is_bool => {
                e.inline = true;
                e = e.slot(toggle(game, key, 100.0), 0.0, true);
            }
            _ => {
                let current = opts::opt(game, key);
                match o.values.iter().position(|(v, _)| *v == current) {
                    Some(at) => {
                        let mut c = Choice::new(
                            [0.0, 0.0, 100.0, 20.0],
                            o.values
                                .iter()
                                .map(|(v, _)| Text::literal(opts::value_text(game, o, v)))
                                .collect(),
                            at,
                            move |i, host| {
                                if let Some((v, _)) = o.values.get(i) {
                                    opts::set_cycled(&*host, key, v);
                                }
                            },
                        );
                        // OptionsList.choices: each value's `_desc`.
                        c.tips = o
                            .values
                            .iter()
                            .map(|(v, _)| {
                                let lang = opts::value_lang_key(key, v)?;
                                let desc = tr(game, &format!("{lang}_desc"), "");
                                (!desc.is_empty())
                                    .then(|| WidgetTooltip::new(Text::literal(fill_variables(game, &desc))))
                            })
                            .collect();
                        e = e.slot(c, 0.0, true);
                    }
                    None => e = e.slot(step_button(game, o), 0.0, true),
                }
            }
        }
        self.add(e, depth);
    }

    fn slider(&mut self, key: &'static str, depth: u8, min: f64, max: f64, align: fn(f64) -> f64, percent: bool) {
        let game = self.game;
        let Some(o) = opts::option(key) else { return };
        let mut e = self.row(Look::Value, opts::option_label(game, o), key);
        let stored = opts::num(game, key);
        let shown = if percent { stored / 100.0 } else { stored };
        let s = Slide::new([0.0, 0.0, 100.0, 20.0], min, max, shown, align, move |v, host| {
            let text = if percent {
                format!("{}", (v * 100.0).round() as i64)
            } else {
                opts::trim2(v)
            };
            opts::set(&*host, key, &text);
        });
        e = e.slot(s, 0.0, true);
        self.add(e, depth);
    }

    fn input(&mut self, key: &'static str, depth: u8, min: i64, max: i64) {
        let game = self.game;
        let Some(o) = opts::option(key) else { return };
        let mut e = self.row(Look::Value, opts::option_label(game, o), key);
        e = e.slot(int_box(&opts::opt(game, key), key, min, max), 0.0, true);
        self.add(e, depth);
    }

    fn key(&mut self, name: &'static str) {
        let game = self.game;
        let Some(i) = client::KEYS.iter().position(|k| k[0] == name) else {
            return;
        };
        let label = tr(game, &format!("key.jade.{name}"), client::KEYS[i][1]);
        let mut e = Entry::new(Look::Plain, Text::literal(label.as_str()));
        e.words = vec![label.to_lowercase()];
        // WailaConfigScreen: the two recipe keys say what they do.
        let desc = tr(game, &format!("gui.jade.{name}.desc"), "");
        if !desc.is_empty() {
            e.words.push(desc.to_lowercase());
            e.desc.push(Text::literal(desc));
        }
        e = e.slot(KeyBtn::new(i), 0.0, true);
        self.add(e, 0);
    }

    fn button(&mut self, label: String, key: &str, btn: Btn) {
        let e = self.row(Look::Plain, label, key).slot(btn, 0.0, true);
        self.add(e, 0);
    }

    fn items(&mut self, items: &[PageItem]) {
        let game = self.game;
        for item in items {
            match *item {
                Head(lang) => self.title(tr(game, lang, lang), WHITE),
                Danger(lang) => self.title(tr(game, lang, lang), DANGER),
                Opt(key, depth) => self.option(key, depth),
                Slider(key, depth, min, max, align, percent) => self.slider(key, depth, min, max, align, percent),
                Input(key, depth, min, max) => self.input(key, depth, min, max),
                Key(name) => self.key(name),
                Adjust => self.button(
                    tr(game, "config.jade.overlay_pos", "Overlay Position"),
                    "overlay_pos",
                    Btn::new(
                        [0.0, 0.0, 100.0, 20.0],
                        Text::literal(tr(game, "config.jade.overlay_pos.adjust", "Adjust...")),
                        |_, _| {
                            with_ui(|ui| {
                                ui.adjusting = true;
                                ui.dirty = Dirty::All;
                            });
                        },
                    ),
                ),
                Reload => self.button(
                    tr(game, "config.jade.reload_plugins", "Reload Plugins"),
                    "reload_plugins",
                    Btn::new(
                        [0.0, 0.0, 100.0, 20.0],
                        Text::literal(tr(game, "config.jade.reload_plugins.button", "Reload")),
                        |_, host| {
                            opts::reload_keep_values(&*host);
                            overlay::with(|c| {
                                c.block_data = None;
                                c.entity_data = None;
                            });
                            let _ = host
                                .play_local_sound(&SoundPlay::ui("minecraft:entity.player.levelup"), 0);
                            mark(Dirty::Body);
                        },
                    ),
                ),
                Reset => {
                    self.button(
                        tr(game, "config.jade.reset_settings", "Reset Settings"),
                        "reset_settings",
                        Btn::new(
                            [0.0, 0.0, 100.0, 20.0],
                            colored(tr(game, "controls.reset", "Reset"), DANGER & 0xFF_FFFF),
                            |_, _| {
                                with_ui(|ui| {
                                    ui.confirm = Some(Confirm::Reset);
                                    ui.dirty = Dirty::All;
                                });
                            },
                        ),
                    );
                    if let Some(e) = self.entries.last_mut() {
                        e.title_color = DANGER;
                    }
                }
            }
        }
    }

    /// The options other mods added (IWailaClientRegistration.addConfig), under each mod's name.
    fn plugin_options(&mut self) {
        let game = self.game;
        let mut all: Vec<(&'static str, Option<crate::api::TypedOption>)> = opts::plugin_options()
            .into_iter()
            .map(|(k, _, _)| (k, None))
            .chain(
                crate::api::registry(|r| r.typed.clone())
                    .into_iter()
                    .map(|t| (t.key, Some(t))),
            )
            .collect();
        all.sort_by_key(|(key, _)| option_namespace(key).to_owned());
        let labels: Vec<(&'static str, &'static str)> = opts::plugin_options()
            .into_iter()
            .map(|(k, l, _)| (k, l))
            .collect();
        let mut last = None;
        for (key, typed) in all {
            let ns = option_namespace(key);
            if last != Some(ns) {
                self.title(overlay::mod_name(game, ns), WHITE);
                last = Some(ns);
            }
            let label = match &typed {
                Some(t) => t.label,
                None => labels.iter().find(|(k, _)| *k == key).map_or(key, |(_, l)| *l),
            };
            let label = tr(game, label, label);
            let mut e = self.row(Look::Value, label, key);
            match typed.map(|t| t.kind) {
                None => {
                    e.inline = true;
                    e = e.slot(toggle(game, key, 100.0), 0.0, true);
                }
                Some(crate::api::OptionKind::Cycle(values)) => {
                    let current = opts::opt(game, key);
                    let at = values.iter().position(|(v, _)| *v == current).unwrap_or(0);
                    e = e.slot(
                        Choice::new(
                            [0.0, 0.0, 100.0, 20.0],
                            values.iter().map(|(_, l)| Text::literal(tr(game, l, l))).collect(),
                            at,
                            move |i, host| {
                                if let Some((v, _)) = values.get(i) {
                                    opts::set(&*host, key, v);
                                }
                            },
                        ),
                        0.0,
                        true,
                    );
                }
                Some(crate::api::OptionKind::Slider { min, max, step }) => {
                    let current = crate::api::plugin_num(game, key);
                    let mut s = Slide::new([0.0, 0.0, 100.0, 20.0], min, max, current, same, move |v, host| {
                        opts::set(&*host, key, &crate::api::slider_text(v, step));
                    });
                    s.step = step;
                    e = e.slot(s, 0.0, true);
                }
                Some(crate::api::OptionKind::Text(valid)) => {
                    let mut field = text_box(&opts::opt(game, key));
                    field.valid = Some(Box::new(move |s: &str| s.len() <= 256 && valid(s)));
                    let field = field.on_change(move |s, host| {
                        if s.len() <= 256 && valid(s) {
                            opts::set(&*host, key, s);
                        }
                    });
                    e = e.slot(field, 0.0, true);
                }
            }
            self.add(e, 0);
        }
    }
}

/// InputOptionValue's box: 98 by 18, its text 4 in and 5 down, white (red while invalid).
fn text_box(value: &str) -> Edit {
    let mut field = Edit::new([0.0, 0.0, 98.0, 18.0], 256, value);
    field.text_x = 4.0;
    field.text_y = 5.0;
    field.inner_w = 90.0;
    field.text_color = WHITE;
    field
}

/// A whole number typed in: kept when it passes, else red and Save & Quit refused.
fn int_box(value: &str, key: &'static str, min: i64, max: i64) -> Edit {
    let mut field = text_box(value);
    field.valid = Some(Box::new(move |s: &str| int_in(s, min, max).is_some()));
    field.on_change(move |s, host| {
        if let Some(v) = int_in(s, min, max) {
            opts::set(&*host, key, &v.to_string());
        }
    })
}

fn build(game: &dyn ClientHost, page: Page) -> Vec<Entry> {
    let mut b = Builder {
        game,
        entries: Vec::new(),
        title: None,
        last: Vec::new(),
    };
    match page {
        Page::Home => {}
        Page::Mod => b.items(MOD_PAGE),
        Page::Plugins => {
            b.items(PLUGIN_PAGE);
            if opts::on(game, "accessibility_plugin") {
                b.items(ACCESS_PAGE);
            }
            b.plugin_options();
        }
        // ProfileConfigScreen.createOptions.
        Page::Profiles => {
            b.title(tr(game, "config.jade.profiles", "Profiles"), WHITE);
            let mut enabled = b.row(
                Look::Value,
                tr(game, "config.jade.enable_profiles", "Enabled"),
                "enable_profiles",
            );
            enabled = enabled.slot(toggle(game, "enable_profiles", 100.0), 0.0, true);
            b.add(enabled, 0);
            for i in 0..4 {
                b.add(profile_entry(game, i), 0);
            }
            b.title(tr(game, "config.jade.key_binds", "Key Binds"), WHITE);
            for name in ["profile.0", "profile.1", "profile.2", "profile.3"] {
                b.key(name);
                if let Some(e) = b.entries.last_mut() {
                    e.refresh = Some(refresh_disabled);
                }
            }
        }
    }
    b.entries
}

/// ProfileEntry: its name in a box that shows its background only when pointed at, Use, and Save (Ctrl saves
/// without asking).
fn profile_entry(game: &dyn ClientHost, i: usize) -> Entry {
    let hint = tr(game, &format!("config.jade.profile.{i}"), &format!("#{i}"));
    let mut e = Entry::new(Look::Plain, Text::literal(profile_title(game, i)));
    e.words = vec![hint.to_lowercase()];
    e.tag = i;
    e.refresh = Some(refresh_profile);
    let mut field = Edit::new([0.0, 0.0, 150.0, 20.0], 100, &profile_name(game, i))
        .on_change(move |text, host| opts::set(&*host, &format!("profile_name_{i}"), text));
    field.text_x = 4.0;
    field.text_y = 7.0;
    field.inner_w = 150.0 - 4.0 - 12.0;
    field.backdrop = Backdrop::Hovering;
    field.hint = Some(Text::literal(hint));
    e.title_max = Some(field.inner_w);
    e.slot(field, 6.0, false)
        .slot(
            Btn::new(
                [0.0, 0.0, 48.0, 20.0],
                Text::literal(tr(game, "gui.jade.profile.use", "Use")),
                move |_, host| opts::use_profile(&*host, &i.to_string()),
            ),
            0.0,
            true,
        )
        .slot(
            Btn::new(
                [0.0, 0.0, 48.0, 20.0],
                Text::literal(tr(game, "selectWorld.edit.save", "Save")),
                move |_, host| {
                    if host.modifiers().bits & 2 != 0 {
                        opts::save_profile(&*host, &i.to_string());
                    } else {
                        with_ui(|ui| {
                            ui.confirm = Some(Confirm::SaveProfile(i));
                            ui.dirty = Dirty::All;
                        });
                    }
                },
            ),
            52.0,
            true,
        )
}

/// KeybindOptionButton: a press waits for the next key (OptionsList.selectedKey), shown `> key <` in yellow.
struct KeyBtn {
    rect: [f32; 4],
    key: usize,
    active: bool,
    alpha: f32,
    label: Text,
    /// The label as made: while waiting or not, and when.
    made: Option<(bool, u64)>,
}

impl KeyBtn {
    fn new(key: usize) -> Self {
        Self {
            rect: [0.0, 0.0, 100.0, 20.0],
            key,
            active: true,
            alpha: 1.0,
            label: Text::literal(""),
            made: None,
        }
    }
}

impl ScreenWidget for KeyBtn {
    fn bounds(&self) -> [f32; 4] {
        self.rect
    }
    fn active(&self) -> bool {
        self.active
    }
    fn render(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        _mouse: [f32; 2],
        hovered: bool,
        focused: bool,
        _partial_tick: f32,
    ) {
        let waiting = shared(|s| s.selecting == Some(self.key));
        let now = host.millis();
        // The binding's name, again when it may have changed.
        if self
            .made
            .is_none_or(|(w, at)| w != waiting || now.saturating_sub(at) > 500)
        {
            self.made = Some((waiting, now));
            let name = client::key_label(host, client::KEYS[self.key][0]);
            self.label = if waiting {
                let mut style = mod_api::text::TextStyle::default();
                style.color = Some("white".to_owned());
                style.underlined = Some(true);
                colored("> ", 0xFF_FF55)
                    .append(Text::literal(name).with_style(style))
                    .append(colored(" <", 0xFF_FF55))
            } else {
                Text::literal(name)
            };
        }
        draw_button(draw, self.rect, &self.label, self.active, hovered || focused, self.alpha);
    }
    fn mouse_clicked(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        _modifiers: u32,
        _double_click: bool,
    ) -> bool {
        if button != 0 || !self.active || !hit(self.rect, mouse) {
            return false;
        }
        click_sound(&*host);
        shared(|s| s.selecting = Some(self.key));
        true
    }
    fn key_pressed(&mut self, host: &mut dyn ClientHost, key: &str, _repeat: bool, _modifiers: u32) -> bool {
        if !self.active || !matches!(key, "key.keyboard.enter" | "key.keyboard.space" | "key.keyboard.keypad.enter") {
            return false;
        }
        click_sound(&*host);
        shared(|s| s.selecting = Some(self.key));
        true
    }
    fn narration(&self, _mouse: [f32; 2]) -> Option<WidgetNarration> {
        Some(WidgetNarration::Button {
            message: self.label.clone(),
            active: self.active,
        })
    }
}

impl Control for KeyBtn {
    fn set_pos(&mut self, x: f32, y: f32) {
        self.rect[0] = x;
        self.rect[1] = y;
    }
    fn set_width(&mut self, w: f32) {
        self.rect[2] = w;
    }
    fn set_active(&mut self, active: bool) {
        self.active = active;
    }
    fn set_alpha(&mut self, a: f32) {
        self.alpha = a;
    }
}

/// Leaves the position adjuster for the option screen.
fn exit_adjusting(game: &dyn ClientHost) {
    opts::commit(game);
    with_ui(|ui| {
        ui.adjusting = false;
        ui.sample = None;
        ui.dirty = Dirty::All;
    });
}

/// OverlayRenderer under PreviewOptionsScreen: the box over the screen, gone under the pointer, and while adjusting
/// the box to drag over the dimmed screen (PreviewOptionsScreen.mouseClicked: the overlay to drag, the screen's edges
/// to send it to, the centre to leave).
struct Preview {
    adjusting: bool,
    size: [f32; 2],
    /// `OverlayRenderer.animation.expectedRect`, as last drawn.
    rect: [f32; 4],
    /// The pointer's offset from the overlay's centre while it is dragged (PreviewOptionsScreen.dragOffset).
    drag: Option<[f32; 2]>,
}

impl Preview {
    fn new(adjusting: bool, size: [f32; 2]) -> Self {
        Self {
            adjusting,
            size,
            rect: [0.0; 4],
            drag: None,
        }
    }

    /// PreviewOptionsScreen.moveOverlay: as the same settings as the presets, kept when it is let go.
    fn move_overlay(&self, game: &dyn ClientHost, center_x: f32, center_y: f32, snap: bool) {
        let [w, h] = self.size;
        let [_, _, rw, rh] = self.rect;
        let (ax, ay) = (calculate_anchor(center_x, w, rw), calculate_anchor(center_y, h, rh));
        let px = (center_x + rw * (ax - 0.5)) / w;
        let py = 1.0 - (center_y + rh * (ay - 0.5)) / h;
        let px = try_flip(game, maybe_snap(px, snap)).clamp(0.0, 1.0);
        let py = maybe_snap(py, snap).clamp(0.0, 1.0);
        opts::set_live(game, "overlay_x", format!("custom:{px}:{}", try_flip(game, ax)));
        opts::set_live(game, "position", format!("custom:{py}:{ay}"));
    }
}

impl ScreenWidget for Preview {
    fn bounds(&self) -> [f32; 4] {
        if self.adjusting {
            [0.0, 0.0, self.size[0], self.size[1]]
        } else {
            // Nothing to click: the box is drawn, not pressed.
            [0.0, 0.0, 1.0, 1.0]
        }
    }

    fn active(&self) -> bool {
        self.adjusting
    }

    fn render(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
        _hovered: bool,
        _focused: bool,
        _partial_tick: f32,
    ) {
        // The box for what is looked at now, as the HUD would draw it; what it sees is asked of the server as there.
        let seen = overlay::look(host);
        overlay::with(|c| {
            c.seen = seen.clone();
            c.active = true;
        });
        let built = seen.and_then(|s| overlay::build(host, &s));
        let (preview, sample) = with_ui(|ui| (ui.preview, ui.sample.take())).unwrap_or((false, None));
        let sample = match sample {
            None if self.adjusting && built.is_none() => Some(overlay::sample_box(host)),
            other => other,
        };
        let [w, h] = draw.size();
        if self.adjusting {
            // PreviewOptionsScreen.extractRenderState.
            let mut batch = Gfx::new(&mut *draw, host);
            batch.fill([0.0, 0.0, w, h], 0x8080_8080);
            let text = tr(host, "config.jade.overlay_pos.exit", "Press ESC or click the center to exit");
            let tw = gfx::width(host, &text);
            let (tx, ty) = (((w - tw) / 2.0).floor(), (h / 2.0).floor() - 7.0);
            batch.fill([tx - 4.0, ty - 4.0, tw + 8.0, 17.0], 0x8800_0000);
            batch.text(&text, [tx, ty], WHITE, false);
        }
        let shown = match (&built, &sample) {
            (Some(b), _) => Some(b),
            (None, Some(s)) if self.adjusting => Some(s),
            _ => None,
        };
        if let Some(shown) = shown {
            let rect = overlay::box_rect(host, [w, h], shown, self.adjusting);
            self.rect = rect;
            // Gone under the pointer unless it is what's being changed (`forcePreviewOverlay`).
            if self.adjusting || (preview && !hit(rect, mouse)) {
                overlay::draw_box(&mut *draw, host, shown, self.adjusting, false);
            }
            if self.adjusting {
                let [rx, ry, rw, rh] = rect;
                let mut batch = Gfx::new(&mut *draw, host);
                // The guides at the middle a position snaps to.
                if overlay::custom_axis(&opts::opt(host, "overlay_x")).is_some_and(|(p, _)| p == 0.5) {
                    batch.fill([(w / 2.0).floor(), (ry - 5.0).floor(), 1.0, rh + 9.0], 0xFF00_00FF);
                }
                if overlay::custom_axis(&opts::opt(host, "position")).is_some_and(|(p, _)| p == 0.5) {
                    batch.fill([(rx - 5.0).floor(), (h / 2.0).floor(), rw + 9.0, 1.0], 0xFF00_00FF);
                }
            }
        }
        with_ui(|ui| ui.sample = sample);
    }

    fn mouse_clicked(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        _modifiers: u32,
        _double_click: bool,
    ) -> bool {
        if !self.adjusting || button != 0 {
            return false;
        }
        let r = self.rect;
        if hit(r, mouse) {
            self.drag = Some([mouse[0] - (r[0] + r[2] / 2.0), mouse[1] - (r[1] + r[3] / 2.0)]);
            return true;
        }
        let [w, h] = self.size;
        let x_index = ((mouse[0] / (w / 3.0)) as i32).clamp(0, 2);
        let y_index = ((mouse[1] / (h / 3.0)) as i32).clamp(0, 2);
        if x_index == 1 && y_index == 1 {
            exit_adjusting(&*host);
        } else {
            let (fx, fy) = (x_index as f32 / 2.0, y_index as f32 / 2.0);
            let fx = try_flip(&*host, fx);
            opts::set_live(&*host, "overlay_x", format!("custom:{fx}:{fx}"));
            opts::set_live(&*host, "position", format!("custom:{}:{fy}", 1.0 - fy));
            opts::commit(&*host);
        }
        true
    }

    fn mouse_dragged(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        _button: i32,
        _delta: [f32; 2],
        _modifiers: u32,
    ) -> bool {
        let Some(off) = self.drag else { return false };
        let ctrl = host.modifiers().bits & 2 != 0;
        self.move_overlay(&*host, mouse[0] - off[0], mouse[1] - off[1], !ctrl);
        true
    }

    fn mouse_released(&mut self, host: &mut dyn ClientHost, _mouse: [f32; 2], _button: i32, _modifiers: u32) -> bool {
        if self.drag.take().is_none() {
            return false;
        }
        opts::commit(&*host);
        true
    }

    fn key_pressed(&mut self, host: &mut dyn ClientHost, key: &str, _repeat: bool, modifiers: u32) -> bool {
        if !self.adjusting {
            return false;
        }
        // PreviewOptionsScreen.moveOverlayRelatively.
        let step = if modifiers & 1 != 0 { 20.0 } else { 2.0 };
        let [rx, ry, rw, rh] = self.rect;
        let (cx, cy) = (rx + rw / 2.0, ry + rh / 2.0);
        match key {
            "key.keyboard.up" => self.move_overlay(&*host, cx, cy - step, false),
            "key.keyboard.down" => self.move_overlay(&*host, cx, cy + step, false),
            "key.keyboard.left" => self.move_overlay(&*host, cx - step, cy, false),
            "key.keyboard.right" => self.move_overlay(&*host, cx + step, cy, false),
            _ => return false,
        }
        true
    }

    fn narration(&self, _mouse: [f32; 2]) -> Option<WidgetNarration> {
        self.adjusting.then(|| WidgetNarration::Text {
            message: Text::literal("Drag or click the screen edge to adjust position. Press ESC or click the center to exit."),
        })
    }
}

/// `plugin_ae2.power_storage` or `ae2_power_storage`: the mod a plugin's option belongs to.
fn option_namespace(key: &str) -> &str {
    let key = key.strip_prefix("plugin_").unwrap_or(key);
    // `plugin_<modid>.<name>`: the mod id may hold `_`.
    if let Some((ns, _)) = key.split_once('.') {
        return ns;
    }
    key.split('_').next().unwrap_or(key)
}

/// `calculateAnchor`.
fn calculate_anchor(center: f32, size: f32, rect_size: f32) -> f32 {
    let anchor = center / size;
    if anchor < 0.25 {
        return 0.0;
    }
    if anchor > 0.75 {
        return 1.0;
    }
    let half = rect_size / 2.0;
    let tolerance = (half / 2.0 - 3.0).min(15.0);
    if (center + half - size / 2.0).abs() < tolerance {
        1.0
    } else if (center - half - size / 2.0).abs() < tolerance {
        0.0
    } else {
        0.5
    }
}

/// `maybeSnap`.
fn maybe_snap(value: f32, snap: bool) -> f32 {
    if snap && value > 0.475 && value < 0.525 { 0.5 } else { value }
}

/// `accessibility.tryFlip`.
fn try_flip(game: &dyn ClientHost, value: f32) -> f32 {
    if opts::on(game, "flip_main_hand") && game.gui_options().main_hand_left {
        1.0 - value
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_only_goes_up() {
        assert_eq!(Dirty::Body.max_with(Dirty::All), Dirty::All);
        assert_eq!(Dirty::All.max_with(Dirty::Body), Dirty::All);
        assert_eq!(Dirty::None.max_with(Dirty::None), Dirty::None);
    }

    #[test]
    fn plugin_options_group_under_their_mod() {
        assert_eq!(option_namespace("plugin_ae2.power_storage"), "ae2");
        assert_eq!(option_namespace("ae2_power_storage"), "ae2");
    }

    #[test]
    fn anchors_snap_to_the_edges_and_the_middle() {
        assert_eq!(calculate_anchor(10.0, 400.0, 100.0), 0.0);
        assert_eq!(calculate_anchor(390.0, 400.0, 100.0), 1.0);
        assert_eq!(calculate_anchor(200.0, 400.0, 100.0), 0.5);
        assert_eq!(maybe_snap(0.49, true), 0.5);
        assert_eq!(maybe_snap(0.49, false), 0.49);
    }

    #[test]
    fn typed_whole_numbers_keep_to_their_range() {
        assert_eq!(int_in("40", 5, 40), Some(40));
        assert_eq!(int_in("+7", 1, 99), Some(7));
        assert_eq!(int_in("4", 5, 40), None);
        assert_eq!(int_in("4.5", 0, 54), None);
        assert_eq!(int_in("", 0, 54), None);
        assert_eq!(int_in("-", 0, 54), None);
    }

    #[test]
    fn sliders_align_as_java() {
        assert_eq!(halves(7.8), 7.5);
        assert_eq!(whole(8.6), 9.0);
        assert_eq!(same(0.37), 0.37);
    }

    #[test]
    fn every_page_item_names_a_known_option() {
        for item in MOD_PAGE.iter().chain(PLUGIN_PAGE).chain(ACCESS_PAGE) {
            if let Opt(key, _) | Slider(key, _, _, _, _, _) | Input(key, _, _, _) = *item {
                assert!(opts::option(key).is_some(), "{key}");
            }
        }
    }
}
