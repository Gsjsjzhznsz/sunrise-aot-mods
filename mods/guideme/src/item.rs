//! Java GuideME's guide item: `guideme:guide`, whose `guideme:guide_id` component (`"ae2:guide"`, or just `"ae2"`)
//! names the guide it opens. GuideME's creative tab holds one per installed guide, named after it, as Java's does.
//! Using it opens that guide's start page.
//!
//! The creative tab's stacks carry the id in `minecraft:custom_data` (`{"guideme:guide_id": "ae2:guide"}`) instead of
//! the component: on Sunrise Dev ba1f24e a chat line showing an item with a mod component (`/give`'s "Gave 1 [Guide]")
//! disconnects the client (sunrise#6083, fixed on main). Both are read, so `/give @p
//! guideme:guide[custom_data={"guideme:guide_id":"ae2:guide"}]` works everywhere and Java's
//! `guideme:guide[guideme:guide_id="ae2:guide"]` where #6083 is in.
use crate::{book, view};
use mod_api::*;

pub(crate) const ITEM: &str = "guideme:guide";
pub(crate) const GUIDE_ID: &str = "guideme:guide_id";
const CUSTOM_DATA: &str = "minecraft:custom_data";
/// The creative tab (`data/guideme/sunrise/creative_tab/main.json`).
pub(crate) const TAB: &str = "guideme:main";

/// The guide id a stack names, if any.
pub(crate) fn guide_id(stack: &ItemStack) -> Option<String> {
    let patch = stack.components()?.as_nbt();
    let own = patch.get(&JavaString::from(GUIDE_ID));
    let custom = match patch.get(&JavaString::from(CUSTOM_DATA)) {
        Some(Tag::Compound(c)) => c.get(&JavaString::from(GUIDE_ID)),
        _ => None,
    };
    match own.or(custom)? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// A guide id's namespace: `ae2:guide` and `ae2` both name AE2's guide (pages in `assets/ae2/ae2guide`).
pub(crate) fn guide_ns(id: &str) -> &str {
    id.split(':').next().unwrap_or(id).trim()
}

/// The index of the guide a stack names, among the loaded guides.
pub(crate) fn guide_index(stack: &ItemStack) -> Option<usize> {
    let id = guide_id(stack)?;
    let ns = guide_ns(&id);
    book::with_guides(|gs| gs.iter().position(|g| !g.commands && !g.pages.is_empty() && g.ns == ns))
}

/// Opens the stack's guide at its start page (on the next frame, as `/guideme` does). False with no such guide.
pub(crate) fn open(stack: &ItemStack) -> bool {
    let Some(gi) = guide_index(stack) else { return false };
    let Some(start) = book::with_guides(|gs| gs.get(gi).map(|g| g.start.clone())) else { return false };
    view::with(|v| v.pending = Some((gi, start)));
    true
}

/// One guide item per loaded guide, named "<guide> Guide", for the creative tab.
pub(crate) fn stacks(host: &dyn ClientHost) -> Vec<ItemStack> {
    let Some(key) = host.item_keys().into_iter().find(|k| k.id(host) == Some(ITEM)) else { return Vec::new() };
    let named = view::tr(host, "item.guideme.guide.named", "%s Guide");
    book::with_guides(|gs| {
        gs.iter()
            .filter(|g| !g.commands && !g.pages.is_empty())
            .filter_map(|g| {
                let mut stack = ItemStack::new(key, 1)?;
                let mut patch = Compound::new();
                let mut data = Compound::new();
                data.insert(JavaString::from(GUIDE_ID), Tag::String(JavaString::from(format!("{}:guide", g.ns).as_str())));
                patch.insert(JavaString::from(CUSTOM_DATA), Tag::Compound(data));
                let name = named.replacen("%s", &view::guide_name(host, g), 1);
                patch.insert(JavaString::from("minecraft:item_name"), Tag::String(JavaString::from(name.as_str())));
                stack.set_components(patch).ok()?;
                Some(stack)
            })
            .collect()
    })
}
