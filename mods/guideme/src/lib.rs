//! GuideME for Sunrise: AE2's guidebook (`appeng.client.guidebook`, LGPL-3.0) as a library mod that
//! every Sunrise mod shares. A mod ships its pages under `assets/<namespace>/ae2guide/` and nothing else: no code, no
//! Rust dependency (Sunrise's packages can't depend on each other's crates). This mod reads every namespace's pages
//! with a client reload listener and shows them:
//!
//! - W (a key mapping, Options > Controls) over an item in any container screen opens that item's page, over the
//!   screen (Sunrise's `mod_screen_open` refuses while another screen is open, so it is an overlay there);
//! - `/guideme [namespace]` opens a guide's start page on the mod's own screen;
//! - the item tooltip says so ("Hold W: guide") for the items with a page;
//! - the guide item (`guideme:guide`, `item.rs`), one per guide in GuideME's creative tab, opens its guide.
//!
//! Pages are AE2's Markdown with its tags (`md.rs`), translated by `_<lang>/` folders, with 3D scenes drawn by the
//! Sunrise's `DrawContext::draw_scene` that turn by dragging and zoom by scrolling.

pub mod api;
mod book;
mod home;
mod item;
mod search;
mod md;
mod snbt;
mod view;

use mod_api::*;

pub(crate) const ID: &str = "guideme";

#[derive(Default)]
struct Mod;

/// The open key's handle, resolved on first use and again when the client's roster was replaced.
static OPEN_KEY: std::sync::Mutex<Option<ModKeyMappingRef>> = std::sync::Mutex::new(None);

fn open_key(host: &dyn ClientHost) -> String {
    let mut cached = OPEN_KEY.lock().unwrap_or_else(|e| e.into_inner());
    for _ in 0..2 {
        let mapping = match *cached {
            Some(m) => m,
            None => match host.mod_key_mapping(ID, "open") {
                Ok(m) => *cached.insert(m),
                Err(_) => break,
            },
        };
        match mapping.binding(host) {
            Ok((k, _)) => return k.to_owned(),
            Err(ModKeyRefusal::Stale) => *cached = None,
            Err(_) => break,
        }
    }
    "key.keyboard.w".to_owned()
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        // The installed packages' names and icons, for the home's gallery.
        *home::PACKAGES.lock().unwrap_or_else(|e| e.into_inner()) = cx
            .mods()
            .iter()
            .map(|p| home::Package {
                id: p.id().to_owned(),
                name: p.name().to_owned(),
                namespaces: p.namespaces().map(str::to_owned).collect(),
                icon: p.icon_path().map(str::to_owned),
            })
            .collect();
        // Java GuideME's guide item: its behaviour is this mod's ItemPart.
        let key = r.item_key(item::ITEM);
        r.item_part(key, Mod);
        r.register_key_mapping(
            KeyRegistration::new("open", "key.keyboard.w").label("key.guideme.open").context(KeyConflictContext::Gui),
        );
    }

    fn component_types(&self, _context: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.register(item::GUIDE_ID.into());
    }

    fn build_creative_mode_tab_contents(&self, host: HostSide, event: &mut BuildCreativeModeTabContentsEvent<'_>) {
        // The guides are client assets: the client fills the tab (the creative screen is built there).
        let HostSide::Client(host) = host else { return };
        if event.tab != item::TAB {
            return;
        }
        for stack in item::stacks(&*host) {
            let _ = event.output.insert(CreativeTabPlacement::Last, stack, CreativeTabVisibility::Both);
        }
    }

    fn add_client_reload_listeners(&self, _context: &dyn ClientReloadListenerContext, event: &mut AddClientReloadListenersEvent<'_>) {
        for (id, folder, commands) in [("guideme:pages", "ae2guide", false), ("guideme:commands", "commands", true)] {
            let (Ok(id), Ok(conv)) = (Identifier::parse(id), FileToIdConverter::new(folder, "")) else { continue };
            if let Err(e) = event.listeners.add_listener(id, conv, book::listener(commands)) {
                eprintln!("[guideme] {folder} not read: {e:?}");
            }
        }
    }

    fn register_client_commands(&self, _host: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        // `/guideme [namespace] [page.md]`: that guide's page (a test's way in); an unknown page, the start page.
        event.commands.push(Command::new("guideme [namespace:word] [page:text]").executes_client(|host, call| {
            let arg = |n: &str| match call.argument(n) {
                Some(CommandArgumentValue::String(s)) => Some(s.trim().to_owned()),
                _ => None,
            };
            let (ns, page) = (arg("namespace"), arg("page"));
            if ns.is_none() {
                // `/guideme` alone: the home (every mod's guide).
                view::with(|v| v.pending = Some((usize::MAX, String::new())));
                return Some(1);
            }
            let target = book::with_guides(|gs| {
                gs.iter()
                    .enumerate()
                    .find(|(_, g)| !g.commands && ns.as_deref().is_none_or(|n| g.ns == n))
                    .map(|(i, g)| (i, page.clone().filter(|p| g.pages.contains_key(p)).unwrap_or_else(|| g.start.clone())))
            });
            let found = target.is_some();
            if let Some(t) = target {
                view::with(|v| v.pending = Some(t));
            }
            if !found {
                // An unknown namespace: say so on the action bar, not as the command's failure ("An unexpected error").
                let what = ns.as_deref().unwrap_or("?");
                let msg = view::tr(host, "guideme.no_guide", "No guide for %s").replacen("%s", what, 1);
                let _ = host.set_overlay_message(Text::literal(msg), false);
            }
            Some(i32::from(found))
        }));
    }

    fn datapack_sync(&self, _host: &mut dyn ServerHost, event: &mut DatapackSyncEvent<'_>) {
        // The recipes the pages show, from the server's table (mods' data included), and the guides' own types.
        let extra: Vec<String> = book::with_guides(|gs| gs.iter().flat_map(|g| g.recipe_types.clone()).collect());
        for t in view::VANILLA_KINDS.iter().map(|s| (*s).to_owned()).chain(extra) {
            if !event.recipe_types.contains(&t) {
                event.recipe_types.push(t);
            }
        }
    }

    fn render_frame_pre(&self, host: &mut dyn ClientHost, _event: &mut RenderFramePreEvent) {
        // A clicked `<CommandLink>`: run it as typed in chat (the server checks permissions).
        if let Some(c) = view::with(|v| v.command.take()) {
            let line = if c.starts_with('/') { c } else { format!("/{c}") };
            let _ = host.send_chat(&line);
        }
        // The guide closed by a click (its x, a `<CommandLink>`) while on its own screen (`/guideme`): close that
        // screen too, or an empty one stays open and the next `/guideme` can't open over it.
        if host.mod_screen() == Some(ID) && !view::with(|v| v.open || v.pending.is_some()) {
            host.mod_screen_close(ID);
        }
        let Some((g, page)) = view::with(|v| v.pending.take()) else { return };
        // The chat screen the command came from closes first; then the mod's own screen can open.
        if host.mod_screen_open(ID) {
            view::with(|v| {
                v.close();
                v.lang = view::language(host);
                if g == usize::MAX {
                    v.go_home();
                } else {
                    v.go(g, page);
                }
                v.own_screen = true;
            });
        } else {
            view::with(|v| v.pending = Some((g, page)));
        }
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        if view::open_or_busy() {
            return;
        }
        let id = event.stack.item().id(host).unwrap_or_default().to_owned();
        if book::page_of_item(&id).is_some() {
            let key = open_key(host);
            let name = key.rsplit('.').next().unwrap_or("w").to_uppercase();
            let line = host
                .translate("guideme.hint")
                .map(|t| t.replacen("%s", &name, 1))
                .unwrap_or_else(|| format!("Press {name} for the guide"));
            // Dev 7cfdf81: tooltip lines are a live view; push takes the text and colour.
            let _ = event.lines.push(Text::literal(line), 0xFF80_8080);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let own = view::with(|v| v.own_screen);
        if own && host.mod_screen() != Some(ID) {
            return;
        }
        view::draw(host, &mut *event.draw, event.screen.mouse, host.millis());
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if overlay_screen(event.screen.id) {
            return Flow::Continue;
        }
        let key = open_key(host);
        if view::with(|v| v.open && v.home) && event.key != "key.keyboard.escape" {
            // The home's search takes the keys (W included: it is typed, not a close).
            view::home_key(event.key);
            return Flow::Cancel;
        }
        // R / U over an item in the guide: JEI's recipes or uses for it, over the screen under the guide.
        if matches!(event.key, "key.keyboard.r" | "key.keyboard.u")
            && let Some(view::Target::Item(id)) = view::with(|v| if v.open { v.target_at(event.screen.mouse) } else { None })
        {
            // JEI depends on GuideME (not the other way), so it takes the request through `api::take_recipe_request`.
            *api::RECIPE_REQUEST.lock().unwrap_or_else(|e| e.into_inner()) = Some((id, event.key == "key.keyboard.u"));
            return Flow::Cancel;
        }
        if view::with(|v| v.open) {
            match event.key {
                "key.keyboard.escape" => view::with(|v| v.close()),
                "key.keyboard.backspace" => view::with(|v| v.back()),
                k if k == key && !view::with(|v| v.own_screen) => view::with(|v| v.close()),
                _ => {}
            }
            // Escape on our own screen also closes the screen itself.
            return if event.key == "key.keyboard.escape" && view::with(|v| v.own_screen) { Flow::Continue } else { Flow::Cancel };
        }
        if event.key == key
            && let Some(item) = host.screen_hovered_stack().map(|s| s.item())
            && let Some((g, page)) = book::page_of_item(item.id(host).unwrap_or_default())
        {
            view::with(|v| {
                v.lang = view::language(host);
                v.go(g, page);
            });
            return Flow::Cancel;
        }
        // W over an inventory with no item under the pointer: the home. Only on the inventory screens (no text field
        // of the game's own takes W there; the anvil's does) and with the pointer over the window itself, so a mod's
        // search box beside it keeps its W.
        if event.key == key
            && event.screen.id == "inventory"
            && event.screen.menu != Some("minecraft:anvil")
            && view::inside(event.screen.rect, event.screen.mouse)
            && host.screen_hovered_stack().is_none()
        {
            view::with(|v| {
                v.lang = view::language(host);
                v.go_home();
            });
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_button_pressed_pre(&self, _host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if overlay_screen(event.screen.id) {
            return Flow::Continue;
        }
        if view::click(event.screen.mouse, event.button) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_button_released_pre(&self, _host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if overlay_screen(event.screen.id) {
            return Flow::Continue;
        }
        if view::release() { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_dragged_pre(&self, _host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if overlay_screen(event.screen.id) {
            return Flow::Continue;
        }
        if view::drag(event.delta) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_scrolled_pre(&self, _host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if overlay_screen(event.screen.id) {
            return Flow::Continue;
        }
        if view::scroll(event.screen.mouse, event.scroll[1] as f32) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_char_typed_pre(&self, _host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if overlay_screen(event.screen.id) {
            return Flow::Continue;
        }
        if view::home_char(event.c) {
            return Flow::Cancel;
        }
        if view::with(|v| v.open) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        view::with(|v| v.close());
    }
}
/// The guide item: using it opens its guide (on the client; the server only swings the hand, as Java's
/// `GuideItem.use` answers success on both sides).
#[mod_api::sunrise_part]
impl ItemPart for Mod {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(_) => Some(if item::open(event.stack) { InteractionResult::Success } else { InteractionResult::Pass }),
            HostSide::Server(_) => Some(if item::guide_id(event.stack).is_some() { InteractionResult::Success } else { InteractionResult::Pass }),
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        if item::guide_id(event.stack).is_some() && item::guide_index(event.stack).is_none() {
            let _ = event.lines.push((Text::literal(view::tr(host, "item.guideme.guide.missing", "This guide isn't installed")), 0xFFFF_5555));
        }
    }
}
#[cfg(test)]
mod tests;

/// The prompts and dialogs Dev f8aa80e's screen input Pre hooks newly reach (debt-59-mounted-screen-widgets): the hooks
/// leave them alone, as on 7cfdf81, where these hooks never saw them.
fn overlay_screen(id: &str) -> bool {
    matches!(
        id,
        "command_prompt" | "link_prompt" | "code_of_conduct" | "server_pack_prompt" | "dialog" | "book_view" | "book_edit" | "book_sign" | "lectern" | "sign_editor"
    )
}
