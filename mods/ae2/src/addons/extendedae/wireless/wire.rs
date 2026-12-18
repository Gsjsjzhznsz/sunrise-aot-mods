//! Shared by menu and screen: the disconnect buttons and the view payload (a data slot is a short, too small here).

use super::logic::{Kind, Status};
use crate::api::Pos;

/// Server to client: the open connector's or hub's view.
pub(super) const NET_VIEW: &str = "extendedae:wireless_connector";

/// `disconnect <port>` is button `DISCONNECT + port`.
const DISCONNECT: i32 = 1;

pub(super) fn disconnect_button(port: usize) -> i32 {
    DISCONNECT + port as i32
}

/// The port a button disconnects; only a hub has such buttons.
pub(super) fn disconnected_port(kind: Kind, id: i32) -> Option<usize> {
    let port = usize::try_from(id.checked_sub(DISCONNECT)?).ok()?;
    (kind == Kind::Hub && port < kind.ports()).then_some(port)
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct PortView {
    pub(super) status: Status,
    /// The linked end's position and block id.
    pub(super) remote: Option<(Pos, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct View {
    pub(super) power: f64,
    pub(super) used: u32,
    pub(super) max: u32,
    pub(super) ports: Vec<PortView>,
}

/// A line each for power, used and max channels, then one a port: `status` or `status x y z block`.
pub(super) fn encode(view: &View) -> String {
    let mut text = format!("{}\n{}\n{}", view.power, view.used, view.max);
    for port in &view.ports {
        text.push_str(&format!("\n{}", port.status.code()));
        if let Some(([x, y, z], block)) = &port.remote {
            text.push_str(&format!(" {x} {y} {z} {block}"));
        }
    }
    text
}

fn decode_port(line: &str) -> Option<PortView> {
    let mut words = line.split(' ');
    let status = Status::from_code(words.next()?.parse().ok()?)?;
    let remote = match words.next() {
        None => None,
        Some(x) => {
            let pos = [x.parse().ok()?, words.next()?.parse().ok()?, words.next()?.parse().ok()?];
            Some((pos, words.next()?.to_owned()))
        }
    };
    words.next().is_none().then_some(PortView { status, remote })
}

/// None for a malformed payload.
pub(super) fn decode(text: &str) -> Option<View> {
    let mut lines = text.split('\n');
    let power = lines.next()?.parse().ok()?;
    let used = lines.next()?.parse().ok()?;
    let max = lines.next()?.parse().ok()?;
    let ports = lines.map(decode_port).collect::<Option<Vec<_>>>()?;
    Some(View { power, used, max, ports })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_round_trips_with_far_positions_and_large_power() {
        let remote = Some(([-29_999_999, -64, 29_999_999], "extendedae:wireless_hub".to_owned()));
        let view = View {
            power: 55_262.04223,
            used: 32,
            max: 32,
            ports: vec![PortView { status: Status::Working, remote }, PortView { status: Status::Unconnected, remote: None }],
        };
        assert_eq!(decode(&encode(&view)), Some(view));
    }

    #[test]
    fn malformed_views_are_refused() {
        for text in ["", "1.0\n0", "1.0\n0\n32\n9", "1.0\n0\n32\n1 2 3", "1.0\n0\n32\n1 2 3 4 a b"] {
            assert_eq!(decode(text), None, "{text:?}");
        }
    }

    #[test]
    fn only_a_hubs_eight_ports_have_a_disconnect_button() {
        for port in 0..8 {
            assert_eq!(disconnected_port(Kind::Hub, disconnect_button(port)), Some(port));
            assert_eq!(disconnected_port(Kind::Connector, disconnect_button(port)), None);
        }
        assert_eq!(disconnected_port(Kind::Hub, disconnect_button(8)), None);
        assert_eq!(disconnected_port(Kind::Hub, 0), None);
        assert_eq!(disconnected_port(Kind::Hub, i32::MIN), None);
    }
}
