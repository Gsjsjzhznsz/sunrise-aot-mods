//! The guide's home: every installed mod that has a guide, as a gallery of tiles (icon and name) under a search
//! field that filters by the mod's name or id as you type. `/guideme` alone and W over an empty part of an inventory
//! open it; a guide's Home button comes back to it.

use std::sync::Mutex;

/// What the game told us about each installed package at startup: id, display name, namespaces, icon path.
#[derive(Clone, Debug, Default)]
pub(crate) struct Package {
    pub id: String,
    pub name: String,
    pub namespaces: Vec<String>,
    pub icon: Option<String>,
}

pub(crate) static PACKAGES: Mutex<Vec<Package>> = Mutex::new(Vec::new());

/// One tile: a guide and how it is shown.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub guide: usize,
    /// The guide's namespace.
    pub ns: String,
    /// The installing package's id (often the namespace).
    pub id: String,
    pub name: String,
    /// The package icon as a resource (`ns:path`), when its manifest's icon sits under `assets/`.
    pub icon: Option<String>,
    /// An item to show when there is no icon: the start page's navigation icon.
    pub item: Option<String>,
}

/// The package icon path (`assets/<ns>/<path>`, as `sunrise-mod.toml`'s `icon` names it) as a resource id.
pub(crate) fn icon_resource(path: &str) -> Option<String> {
    let rest = path.trim_start_matches("./").strip_prefix("assets/")?;
    let (ns, p) = rest.split_once('/')?;
    (!ns.is_empty() && !p.is_empty()).then(|| format!("{ns}:{p}"))
}

/// Whether a tile matches the search: case-insensitive, on the name, the namespace or the package id. Every word of
/// the query must match (`iron fur` finds Iron Furnaces).
pub(crate) fn matches(e: &Entry, query: &str) -> bool {
    let hay = format!("{} {} {}", e.name, e.ns, e.id).to_lowercase();
    query.to_lowercase().split_whitespace().all(|w| hay.contains(w))
}

/// The tiles the search keeps, in order.
pub(crate) fn filter<'a>(all: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    all.iter().filter(|e| matches(e, query)).collect()
}

/// How many tiles of `tile` width (with `gap` between) fit in `width`; at least one.
pub(crate) fn columns(width: f32, tile: f32, gap: f32) -> usize {
    (((width + gap) / (tile + gap)).floor() as usize).max(1)
}

/// The selection after an arrow key, in a grid of `cols` columns and `len` tiles; `None` keeps it.
pub(crate) fn step(sel: usize, cols: usize, len: usize, key: &str) -> usize {
    if len == 0 {
        return 0;
    }
    let sel = sel.min(len - 1);
    match key {
        "key.keyboard.left" => sel.saturating_sub(1),
        "key.keyboard.right" => (sel + 1).min(len - 1),
        "key.keyboard.up" => sel.checked_sub(cols).unwrap_or(sel),
        // Down from a full row onto a shorter last one lands on its last tile.
        "key.keyboard.down" => if sel / cols < (len - 1) / cols { (sel + cols).min(len - 1) } else { sel },
        "key.keyboard.home" => 0,
        "key.keyboard.end" => len - 1,
        _ => sel,
    }
}
