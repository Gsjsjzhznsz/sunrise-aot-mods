use super::*;

const PLAYER_SLOTS: usize = 36;
use crate::addons::extendedae::cutter::{DATA_SLOTS, menu::encode_tank};

fn data(flags: i32, progress: i32, mb: i32) -> [i32; DATA_SLOTS] {
    let mut d = [0; DATA_SLOTS];
    d[D_FLAGS] = flags;
    d[D_PROGRESS] = progress;
    d[D_TANK_MB] = mb;
    d
}

fn centre(r: [f32; 4]) -> [f32; 2] {
    [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]
}

#[test]
fn the_layout_has_upstreams_slots() {
    let layout = layout();
    assert_eq!((layout.width, layout.height), (176.0, 170.0));
    assert_eq!((layout.inventory_x, layout.inventory_y), (8.0, 88.0));
    assert_eq!(layout.slots.len(), 6);
    let at = |i: usize| layout.slots[i].as_ref().unwrap().position;
    assert_eq!((at(INPUT), at(OUTPUT)), ([28.0, 37.0], [109.0, 37.0]));
    assert_eq!((at(CARDS.start), at(CARDS.start + 3)), ([186.0, 8.0], [186.0, 62.0]));
    assert_eq!(slot_position(SLOTS), [8.0, 88.0]);
    assert_eq!(slot_position(SLOTS + 27), [8.0, 146.0]);
}

#[test]
fn no_two_slots_overlap() {
    let all: Vec<[f32; 2]> = (0..SLOTS + PLAYER_SLOTS).map(slot_position).collect();
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            assert!((a[0] - b[0]).abs() >= 18.0 || (a[1] - b[1]).abs() >= 18.0, "{a:?} overlaps {b:?}");
        }
    }
}

#[test]
fn the_tank_fills_from_empty_to_sixteen_pixels() {
    assert_eq!([0, 1000, 8000, 15_999, 16_000].map(fill_height), [0, 1, 8, 15, 16]);
    assert_eq!([-1, 20_000].map(fill_height), [0, 16]);
}

#[test]
fn the_bar_fills_by_whole_pixels_of_eighteen() {
    assert_eq!([0, 10, 11, 100, 199, 200, 400, -4].map(bar_height), [0, 0, 0, 9, 17, 18, 18, 0]);
}

#[test]
fn tank_amounts_are_mb_of_sixteen_thousand() {
    assert_eq!(amount_text("%s mb / %s mb", 100), "100 mb / 16000 mb");
    assert_eq!(amount_text("%s mb / %s mb", 0), "0 mb / 16000 mb");
}

#[test]
fn the_toolbar_button_is_the_only_press() {
    assert_eq!(click(centre(AUTO_EXPORT_BUTTON)), Some(BTN_AUTO_EXPORT));
    assert_eq!(click(centre(TANK)), None);
    assert_eq!(click(centre(PROGRESS_BAR)), None);
    assert_eq!(click([AUTO_EXPORT_BUTTON[0] - 1.0, AUTO_EXPORT_BUTTON[1]]), None);
}

#[test]
fn the_flag_says_auto_export() {
    assert!(auto_export(&data(FLAG_AUTO_EXPORT, 0, 0)));
    assert!(!auto_export(&data(0, 0, 0)));
    assert!(!auto_export(&[]));
}

#[test]
fn the_payload_feeds_the_tank_fluid() {
    receive_tank(encode_tank(Some("minecraft:water")).as_bytes()).expect("decodes");
    assert_eq!(fluid().as_deref(), Some("minecraft:water"));
    receive_tank(encode_tank(None).as_bytes()).expect("decodes");
    assert_eq!(fluid(), None);
    receive_tank(b"minecraft:lava").expect("decodes");
    assert!(receive_tank(&[0xFF, 0xFE]).is_err());
    assert_eq!(fluid().as_deref(), Some("minecraft:lava"));
    client_forget();
    assert_eq!(fluid(), None);
}

#[test]
fn the_tank_and_bar_sit_where_the_texture_draws_them() {
    // The tank is the 16 x 16 well right of the input slot; the bar is the 6 x 18 gauge right of the output.
    assert_eq!((TANK[0], TANK[1]), (INPUT_AT[0] + 18.0, INPUT_AT[1]));
    assert!(PROGRESS_BAR[0] >= OUTPUT_AT[0] + 16.0);
    assert_eq!(PROGRESS_SOURCE, [178.0, 36.0]);
}
