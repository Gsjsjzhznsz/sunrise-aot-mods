//! The insanium farmland's block tint and the tier-6 seeds and essences in the parent's creative tab.

use std::sync::OnceLock;

use mod_api::{
    BlockTintSources, BuildCreativeModeTabContentsEvent, CreativeTabOutput, CreativeTabPlacement,
    CreativeTabVisibility, HostSide, ItemKey, ItemStack, RegisterBlockTintSourcesEvent, Registrar,
    RegistrationContext, VanillaTint,
};

use crate::{runtime, seam};

const OPAQUE: u32 = 0xFF00_0000;

/// The tab entries' item keys in tab order, resolved once at registration.
static TAB_ITEMS: OnceLock<Vec<ItemKey>> = OnceLock::new();

/// The twelve ids the parent's tab gains: each crop's essence, then each crop's seeds.
fn tab_item_ids() -> Vec<&'static str> {
    let essences = runtime::CROPS.iter().map(|crop| crop.essence);
    let seeds = runtime::CROPS.iter().map(|crop| crop.seeds);
    essences.chain(seeds).collect()
}

/// Resolve the tab entries; the items are this package's own, so a missing id refuses the mod at load.
pub(crate) fn register(r: &mut dyn Registrar) {
    let _ = TAB_ITEMS.set(
        tab_item_ids()
            .into_iter()
            .map(|id| r.item_key(id))
            .collect(),
    );
}

/// The insanium farmland's single tint layer, `CropTier.SIX`'s colour.
pub(crate) fn register_block_tint_sources(
    _: &RegistrationContext,
    event: &mut RegisterBlockTintSourcesEvent<'_>,
) {
    farmland_tints(event.sources);
}

fn farmland_tints(sources: &mut dyn BlockTintSources) {
    sources.register(
        vec![VanillaTint::Constant(OPAQUE | seam::INSANIUM_TIER_COLOR).into()],
        vec![runtime::FARMLAND.to_owned()],
    );
}

/// The tier-6 essences and seeds, appended after the parent's own entries (D-MAA2-E).
pub(crate) fn build_creative_mode_tab_contents(
    _: HostSide,
    event: &mut BuildCreativeModeTabContentsEvent<'_>,
) {
    if event.tab != seam::ma::CREATIVE_TAB {
        return;
    }
    let Some(items) = TAB_ITEMS.get() else {
        return;
    };
    append(event.output, items.iter().map(|&item| ItemStack::of(item)));
}

/// Append each stack to both lists; a refusal (an entry already listed) leaves that stack out and the rest in.
fn append(output: &mut dyn CreativeTabOutput, stacks: impl IntoIterator<Item = ItemStack>) {
    for stack in stacks {
        let _ = output.insert(
            CreativeTabPlacement::Last,
            stack,
            CreativeTabVisibility::Both,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::TintLayer;

    #[derive(Default)]
    struct Recorded(Vec<(Vec<TintLayer>, Vec<String>)>);

    impl BlockTintSources for Recorded {
        fn register(&mut self, layers: Vec<TintLayer>, blocks: Vec<String>) {
            self.0.push((layers, blocks));
        }
    }

    #[test]
    fn the_farmland_has_one_constant_layer_of_the_tier_six_colour() {
        let mut sources = Recorded::default();
        farmland_tints(&mut sources);
        assert_eq!(sources.0.len(), 1);
        let (layers, blocks) = &sources.0[0];
        assert_eq!(blocks, &["mysticalagradditions:insanium_farmland"]);
        assert_eq!(layers.len(), 1);
        assert!(matches!(
            layers[0],
            TintLayer::Vanilla(VanillaTint::Constant(0xFF40_005E))
        ));
        assert_eq!(seam::INSANIUM_TIER_COLOR, 0x40005E);
    }

    #[test]
    fn the_tab_gets_the_six_essences_then_the_six_seeds() {
        let ids = tab_item_ids();
        assert_eq!(ids.len(), 12);
        for (index, crop) in runtime::CROPS.iter().enumerate() {
            assert_eq!(ids[index], crop.essence);
            assert_eq!(ids[index + runtime::CROPS.len()], crop.seeds);
        }
        assert!(ids[..6].iter().all(|id| id.ends_with("_essence")));
        assert!(ids[6..].iter().all(|id| id.ends_with("_seeds")));
    }

    #[test]
    fn the_tab_ids_are_this_add_ons_and_distinct() {
        let ids = tab_item_ids();
        let prefix = format!("{}:", seam::NAMESPACE);
        assert!(ids.iter().all(|id| id.starts_with(&prefix)));
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len());
    }

    #[test]
    fn the_tab_is_the_parents() {
        assert_eq!(seam::ma::CREATIVE_TAB, "mysticalagriculture:creative_tab");
    }
}
