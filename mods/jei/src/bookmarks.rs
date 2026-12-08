//! JEI's bookmarks: A over a stack (a screen slot, the panel, the recipe window) bookmarks it or takes it away. The
//! bar sits at the screen's top left, two columns of twelve: left click opens a stack's recipes, right click its
//! uses, Shift-click or the middle button takes it away, and dragging one onto another moves it there. Kept in
//! `config/jei/bookmarks.txt` (the fork's `config_files`), one id a line.

use crate::state::{Jei, Target, inside};
use crate::view::Focus;
use mod_api::*;

const FILE: &str = "jei/bookmarks.txt";
const BUNDLED_FILE: &str = "jei/bookmarks.json";
const ROWS: usize = 12;
const COLUMNS: usize = 2;

pub(crate) fn load(jei: &mut Jei, host: &dyn Host) {
    if jei.bookmarks_loaded || jei.built.is_none() {
        return;
    }
    jei.bookmarks_loaded = true;
    let config = host.config_dir();
    let entries: Vec<_> = match std::fs::read(config.join(FILE)) {
        // A line is an item ID or an item ID followed by a tab and a recipe ID.
        Ok(bytes) => String::from_utf8_lossy(&bytes)
            .lines()
            .map(|line| {
                let line = line.trim();
                let (id, recipe) = line.split_once('\t').unwrap_or((line, ""));
                (id.trim().to_owned(), recipe.trim().to_owned())
            })
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::fs::read(config.join(BUNDLED_FILE))
            .map(|bytes| bundled_bookmarks(&bytes))
            .unwrap_or_default(),
        Err(_) => return,
    };
    (jei.bookmarks, jei.bookmark_recipes) = entries
        .into_iter()
        .filter_map(|(id, recipe)| Some((*jei.ids.get(&id)?, recipe)))
        .unzip();
}

fn bundled_bookmarks(bytes: &[u8]) -> Vec<(String, String)> {
    let Ok(entries) = mod_api::serde_json::from_slice::<Vec<mod_api::serde_json::Value>>(bytes) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            let (item, recipe) = match entry["kind"].as_str()? {
                "item" => (entry["id"].as_str()?, ""),
                "recipe" => {
                    let recipe = entry["recipe_id"].as_str()?;
                    if recipe.is_empty() || recipe.chars().any(char::is_control) {
                        return None;
                    }
                    (entry["output_item"].as_str()?, recipe)
                }
                // The standalone bookmark bar represents items and item-output recipes.
                _ => return None,
            };
            Some((item.to_owned(), recipe.to_owned()))
        })
        .collect()
}

pub(crate) fn save(jei: &Jei, host: &dyn Host) {
    let text: String = jei
        .bookmarks
        .iter()
        .enumerate()
        .map(|(i, k)| match jei.bookmark_recipes.get(i).filter(|r| !r.is_empty()) {
            Some(r) => format!("{}\t{r}\n", k.id(host).unwrap_or_default()),
            None => format!("{}\n", k.id(host).unwrap_or_default()),
        })
        .collect();
    let path = host.config_dir().join(FILE);
    if let Err(e) = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, text.as_bytes())) {
        eprintln!("[jei] bookmarks not saved: {e:?}");
    }
}

/// The bar's place: left of the screen's window, from the top.
/// As [`rect_at`], moved left past the screen's extra areas (a mod's side buttons left of its window). The bar's own
/// area from last frame is among them and is skipped.
pub(crate) fn rect(jei: &Jei, screen: [f32; 4], areas: &[[f32; 4]]) -> Option<[f32; 4]> {
    let mut r = rect_at(jei, screen)?;
    let own = jei.bar_rect;
    for _ in 0..8 {
        let Some(a) = areas.iter().filter(|a| Some(**a) != own).find(|a| crate::extra_areas::overlaps(r, **a)) else { break };
        let x = (a[0] - r[2] - 2.0).floor();
        if x < 2.0 {
            break;
        }
        r[0] = x;
    }
    Some(r)
}

fn rect_at(jei: &Jei, screen: [f32; 4]) -> Option<[f32; 4]> {
    if jei.bookmarks.is_empty() || !jei.show_bar {
        return None;
    }
    let n = jei.bookmarks.len().min(ROWS * COLUMNS);
    // Filled row by row, left to right.
    let cols = n.min(COLUMNS);
    let rows = n.div_ceil(COLUMNS).min(ROWS);
    let w = cols as f32 * 18.0;
    // Anchored at the screen's left edge, filling to the right (the user's choice, 2026-11-27).
    let _ = screen;
    let x = 2.0;
    Some([x, 4.0, w, rows as f32 * 18.0])
}

pub(crate) fn draw(jei: &mut Jei, _host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
    let Some(r) = jei.bar_rect else { return };
    for (i, item) in jei.bookmarks.iter().take(ROWS * COLUMNS).enumerate() {
        // Bare items, no slot frame (as JEI's bookmark list).
        let at = [r[0] + (i % COLUMNS) as f32 * 18.0, r[1] + (i / COLUMNS) as f32 * 18.0];
        if jei.dragging == Some(i) {
            continue;
        }
        draw.item(*item, [at[0] + 1.0, at[1] + 1.0], 16.0);
        // A recipe bookmark: a small corner mark, as JEI marks a bookmarked recipe's output.
        if jei.bookmark_recipes.get(i).is_some_and(|r| !r.is_empty()) {
            draw.fill([at[0] + 1.0, at[1] + 1.0, 4.0, 1.0], 0xFFFF_D040);
            draw.fill([at[0] + 1.0, at[1] + 1.0, 1.0, 4.0], 0xFFFF_D040);
        }
        let cell = [at[0], at[1], 18.0, 18.0];
        if inside(cell, mouse) {
            draw.fill([at[0] + 1.0, at[1] + 1.0, 16.0, 16.0], 0x80FF_FFFF);
        }
        jei.targets.push((cell, Target::Bookmark(i)));
    }
    if let Some(i) = jei.dragging
        && let Some(item) = jei.bookmarks.get(i)
    {
        draw.item(*item, [mouse[0] - 8.0, mouse[1] - 8.0], 16.0);
    }
}

/// A press on the bar: true when it took it.
pub(crate) fn press(jei: &mut Jei, at: [f32; 2], button: i32, shift: bool) -> bool {
    let Some(Target::Bookmark(i)) = jei.target_at(at) else { return false };
    let Some(focus) = jei.bookmark_focus(i) else { return false };
    if shift || button == 2 {
        jei.remove_bookmark(i);
        jei.actions.push(crate::state::Action::SaveBookmarks);
    } else if button == 0 {
        // Left: wait for the release; a drag onto another bookmark moves it there, else it opens the recipes.
        jei.dragging = Some(i);
    } else {
        // Right: the item's uses (a recipe bookmark: its recipe).
        let uses = matches!(focus, Focus::Item(_));
        jei.open(focus, uses);
    }
    true
}

pub(crate) fn release(jei: &mut Jei, at: [f32; 2]) -> bool {
    let Some(from) = jei.dragging.take() else { return false };
    let to = match jei.target_at(at) {
        Some(Target::Bookmark(j)) => Some(j),
        _ => None,
    };
    match to {
        Some(j) if j != from => {
            jei.bookmark_recipes.resize(jei.bookmarks.len(), String::new());
            let item = jei.bookmarks.remove(from);
            let recipe = jei.bookmark_recipes.remove(from);
            let to = j.min(jei.bookmarks.len());
            jei.bookmarks.insert(to, item);
            jei.bookmark_recipes.insert(to, recipe);
            jei.actions.push(crate::state::Action::SaveBookmarks);
        }
        Some(_) => {
            if let Some(focus) = jei.bookmark_focus(from) {
                jei.open(focus, false);
            }
        }
        None => {}
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_item_and_recipe_bookmarks_keep_their_order() {
        let entries = bundled_bookmarks(br#"[
            {"kind":"item","id":"minecraft:iron_ingot"},
            {"kind":"fluid","id":"minecraft:water","amount":1000},
            {"kind":"recipe","recipe_type":"minecraft:crafting","recipe_id":"minecraft:stick","output_item":"minecraft:stick"},
            {"kind":"recipe","recipe_id":"","output_item":"minecraft:gold_ingot"},
            {"kind":"item","id":"minecraft:diamond"}
        ]"#);
        assert_eq!(entries, vec![
            ("minecraft:iron_ingot".to_owned(), String::new()),
            ("minecraft:stick".to_owned(), "minecraft:stick".to_owned()),
            ("minecraft:diamond".to_owned(), String::new()),
        ]);
    }

    #[test]
    fn invalid_bundled_json_leaves_the_list_empty() {
        assert!(bundled_bookmarks(b"[{").is_empty());
    }
}
