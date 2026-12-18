//! `GuiWirelessConnector` and `GuiWirelessHub` over their upstream backgrounds; the linked block shows as its item.

use super::highlight;
use super::logic::{CARD_SLOTS, HUB_PORTS, Kind};
use super::wire::{self, NET_VIEW, PortView, View, disconnect_button};
use crate::api::menu::{PROTOCOL, side_panel, state_button, translate};
use mod_api::*;
use std::sync::{Arc, Mutex};

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 251.0;
const TEXT: u32 = 0xFF40_4040;
const AE2_ICONS: &str = "ae2:gui/states";
const UPGRADE_ICON: [f32; 4] = [240.0, 208.0, 16.0, 16.0];
const BUTTON_BACK: [f32; 4] = [240.0, 240.0, 16.0, 16.0];
const CLEAR_ICON: [f32; 2] = [96.0, 0.0];
const EPP_ICONS: &str = "extendedae:gui/nicons";
const PIN_ICON: [f32; 4] = [16.0, 0.0, 16.0, 16.0];
/// The unplugged socket beside the hub's background.
const EMPTY_PORT: [f32; 4] = [178.0, 3.0, 12.0, 10.0];

const STATUS_LINE: [f32; 4] = [8.0, 20.0, 160.0, 9.0];
const HIGHLIGHT_AT: [f32; 2] = [-18.0, 8.0];
const PREVIEW: [f32; 4] = [24.0, 76.0, 129.0, 63.0];
const PREVIEW_ICON: f32 = 32.0;

// Outlives the screen's factory: the payload for an opening may arrive before its screen is built.
static VIEW: Mutex<Option<View>> = Mutex::new(None);

/// The last view sent, if it is of a `kind`.
fn view(kind: Kind) -> Option<View> {
    VIEW.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|v| v.ports.len() == kind.ports())
}

pub(super) fn client_forget() {
    *VIEW.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn receive(bytes: &[u8]) -> Result<(), PayloadHandleError> {
    let view = std::str::from_utf8(bytes)
        .ok()
        .and_then(wire::decode)
        .ok_or_else(|| PayloadHandleError::Failed(format!("{NET_VIEW}: malformed view payload")))?;
    *VIEW.lock().unwrap_or_else(|e| e.into_inner()) = Some(view);
    Ok(())
}

struct FromServer;

impl IPayloadHandler for FromServer {
    fn handle(&self, payload: PayloadBytes, _cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        receive(&payload.0)
    }
}

pub(super) fn register(r: &mut dyn Registrar) {
    for kind in Kind::ALL {
        let factory = move |_: &dyn ClientHost, _: MenuScreenOpen<'_>| Some(menu_screen(kind));
        if let Err(e) = r.register_menu_screen(kind.menu(), Arc::new(factory)) {
            panic!("extendedae: register_menu_screen {}: {e}", kind.menu());
        }
    }
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar(PROTOCOL);
    reg.play_to_client(PayloadId(NET_VIEW.into()), Some(Arc::new(FromServer)));
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn square(at: [f32; 2]) -> [f32; 4] {
    [at[0], at[1], 16.0, 16.0]
}

fn offset(o: [f32; 2], r: [f32; 4]) -> [f32; 4] {
    [o[0] + r[0], o[1] + r[1], r[2], r[3]]
}

/// A port's middle cell: two columns of four.
fn port_cell(port: usize) -> [f32; 2] {
    [[37.0, 120.0][port % 2], 44.0 + 28.0 * (port / 2) as f32]
}

fn port_highlight(port: usize) -> [f32; 2] {
    let [x, y] = port_cell(port);
    [x - 18.0, y]
}

fn port_disconnect(port: usize) -> [f32; 2] {
    let [x, y] = port_cell(port);
    [x + 18.0, y]
}

#[derive(Debug, PartialEq, Eq)]
enum Hit {
    Highlight(usize),
    Disconnect(usize),
    Port(usize),
}

fn hit(kind: Kind, at: [f32; 2]) -> Option<Hit> {
    match kind {
        Kind::Connector => inside(at, square(HIGHLIGHT_AT)).then_some(Hit::Highlight(0)),
        Kind::Hub => (0..HUB_PORTS).find_map(|port| {
            if inside(at, square(port_highlight(port))) {
                Some(Hit::Highlight(port))
            } else if inside(at, square(port_disconnect(port))) {
                Some(Hit::Disconnect(port))
            } else {
                inside(at, square(port_cell(port))).then_some(Hit::Port(port))
            }
        }),
    }
}

/// The template's `%s`s filled in order.
fn fill(template: &str, args: &[String]) -> String {
    args.iter().fold(template.to_owned(), |text, arg| text.replacen("%s", arg, 1))
}

fn power_line(host: &dyn ClientHost, power: f64) -> String {
    fill(&translate(host, "gui.wireless_connect.power", "Power Usage: %s AE/t"), &[format!("{power:.2}")])
}

fn channel_line(host: &dyn ClientHost, used: u32, max: u32) -> String {
    fill(&translate(host, "gui.wireless_connect.channel", "Channel: %s/%s"), &[used.to_string(), max.to_string()])
}

fn status_line(host: &dyn ClientHost, port: &PortView) -> String {
    let (key, fallback) = port.status.name();
    fill(&translate(host, "gui.wireless_connect.status", "Status: %s"), &[translate(host, key, fallback)])
}

fn remote_line(host: &dyn ClientHost, [x, y, z]: [i32; 3]) -> String {
    fill(&translate(host, "gui.wireless_connect.remote", "Position X: %s, Y: %s, Z: %s"), &[x.to_string(), y.to_string(), z.to_string()])
}

/// Menu order: the card slots, beside the panel.
fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: (0..CARD_SLOTS).map(|i| Some(ScreenSlot { position: [WIDTH + 10.0, 8.0 + 18.0 * i as f32], no_item_icon: None })).collect(),
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn item(host: &dyn ClientHost, d: &mut dyn DrawContext, id: &str, at: [f32; 2], size: f32) {
    if let Some(key) = Identifier::parse(id).ok().and_then(|id| host.item_key(&id)) {
        d.item(key, at, size);
    }
}

fn highlight_button(d: &mut dyn DrawContext, o: [f32; 2], at: [f32; 2]) {
    d.sprite(AE2_ICONS, BUTTON_BACK, offset(o, square(at)), None);
    d.sprite(EPP_ICONS, PIN_ICON, offset(o, square(at)), None);
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, kind: Kind, o: [f32; 2]) {
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    let (background, title, fallback) = match kind {
        Kind::Connector => ("extendedae:gui/wireless_connector", "gui.expatternprovider.wireless_connect", "ME Wireless Connector"),
        Kind::Hub => ("extendedae:gui/wireless_hub", "gui.expatternprovider.wireless_hub", "ME Wireless Hub"),
    };
    d.sprite(background, [0.0, 0.0, WIDTH, HEIGHT], offset(o, [0.0, 0.0, WIDTH, HEIGHT]), None);
    d.text(&translate(host, title, fallback), point([8.0, 6.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    side_panel(d, o, WIDTH, CARD_SLOTS);
    for slot in 0..CARD_SLOTS {
        d.sprite(AE2_ICONS, UPGRADE_ICON, offset(o, square([WIDTH + 10.0, 8.0 + 18.0 * slot as f32])), Some(0x66FF_FFFF));
    }
    let view = view(kind);
    match kind {
        Kind::Connector => {
            highlight_button(d, o, HIGHLIGHT_AT);
            let Some(view) = view else { return };
            let port = &view.ports[0];
            d.text(&status_line(host, port), point([STATUS_LINE[0], STATUS_LINE[1]]), TEXT, false);
            d.text(&power_line(host, view.power), point([8.0, 32.0]), TEXT, false);
            d.text(&channel_line(host, view.used, view.max), point([8.0, 44.0]), TEXT, false);
            if let Some((at, block)) = &port.remote {
                d.text(&remote_line(host, *at), point([8.0, 56.0]), TEXT, false);
                let [x, y, w, h] = PREVIEW;
                item(host, d, block, point([x + (w - PREVIEW_ICON) / 2.0, y + (h - PREVIEW_ICON) / 2.0]), PREVIEW_ICON);
            }
        }
        Kind::Hub => {
            for port in 0..HUB_PORTS {
                highlight_button(d, o, port_highlight(port));
                state_button(d, o, port_disconnect(port), CLEAR_ICON);
            }
            let Some(view) = view else { return };
            d.text(&power_line(host, view.power), point([8.0, 18.0]), TEXT, false);
            d.text(&channel_line(host, view.used, view.max), point([8.0, 30.0]), TEXT, false);
            for (port, state) in view.ports.iter().enumerate() {
                let [x, y] = port_cell(port);
                match &state.remote {
                    Some((_, block)) => item(host, d, block, point([x, y]), 16.0),
                    None => {
                        d.sprite(background, EMPTY_PORT, offset(o, [x + 2.0, y + 3.0, 12.0, 10.0]), None);
                    }
                }
            }
        }
    }
}

fn click(host: &dyn ClientHost, kind: Kind, at: [f32; 2]) -> Option<i32> {
    let view = view(kind)?;
    match hit(kind, at)? {
        Hit::Highlight(port) => {
            if let Some((pos, _)) = &view.ports[port].remote {
                highlight::show(host, *pos);
            }
            None
        }
        Hit::Disconnect(port) => Some(disconnect_button(port)),
        Hit::Port(_) => None,
    }
}

fn tooltip(host: &dyn ClientHost, kind: Kind, at: [f32; 2]) -> Vec<String> {
    let t = |key: &str, fallback: &str| translate(host, key, fallback);
    let view = view(kind);
    match hit(kind, at) {
        Some(Hit::Highlight(_)) => vec![t("gui.wireless_connect.highlight.tooltip", "Highlight the remote Wireless Connector in world.")],
        Some(Hit::Disconnect(_)) => vec![t("gui.wireless_hub.disconnect.tooltip", "Disconnect")],
        Some(Hit::Port(port)) => {
            let Some(state) = view.as_ref().map(|v| &v.ports[port]) else { return Vec::new() };
            match &state.remote {
                Some((pos, _)) => vec![status_line(host, state), remote_line(host, *pos)],
                None => vec![t("gui.wireless_hub.empty_port.tooltip", "Available Port"), status_line(host, state)],
            }
        }
        None if kind == Kind::Connector && inside(at, STATUS_LINE) => {
            view.map(|v| v.ports[0].status.description()).map(|(key, fallback)| t(key, fallback)).into_iter().collect()
        }
        None => Vec::new(),
    }
}

fn menu_screen(kind: Kind) -> MenuScreen {
    MenuScreen::new(layout())
        .with_draw(move |host, frame, d| draw(host, d, kind, frame.origin))
        .with_click(move |host, frame, right| if right { None } else { click(host, kind, frame.at) })
        .with_tooltip(move |host, frame, _slot, lines| {
            // A filled slot arrives with its item's lines, which stay as they are.
            if lines.is_empty() {
                lines.extend(tooltip(host, kind, frame.at).into_iter().map(|l| (Text::literal(l), u32::MAX)));
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hubs_cells_are_two_columns_of_four() {
        assert_eq!(port_cell(0), [37.0, 44.0]);
        assert_eq!(port_cell(1), [120.0, 44.0]);
        assert_eq!(port_cell(7), [120.0, 128.0]);
    }

    #[test]
    fn each_port_has_its_highlight_cell_and_disconnect() {
        let centre = |[x, y]: [f32; 2]| [x + 8.0, y + 8.0];
        for port in 0..HUB_PORTS {
            assert_eq!(hit(Kind::Hub, centre(port_highlight(port))), Some(Hit::Highlight(port)));
            assert_eq!(hit(Kind::Hub, centre(port_cell(port))), Some(Hit::Port(port)));
            assert_eq!(hit(Kind::Hub, centre(port_disconnect(port))), Some(Hit::Disconnect(port)));
        }
        assert_eq!(hit(Kind::Hub, [88.0, 10.0]), None);
        assert_eq!(hit(Kind::Connector, centre(HIGHLIGHT_AT)), Some(Hit::Highlight(0)));
        assert_eq!(hit(Kind::Connector, centre(port_cell(0))), None);
    }

    #[test]
    fn templates_fill_in_order() {
        assert_eq!(fill("Channel: %s/%s", &["3".to_owned(), "32".to_owned()]), "Channel: 3/32");
    }
}
