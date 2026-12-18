//! Quantum Armor's worn 3D model (upstream `QuantumArmorRenderer`), compiled in only with the optional GeckoLib.

use mod_api::Registrar;

/// Called by `armor::register`.
pub(crate) fn register(r: &mut dyn Registrar) {
    #[cfg(feature = "geckolib")]
    gecko::register(r);
    #[cfg(not(feature = "geckolib"))]
    let _ = r;
}

/// The id of both `geckolib/models/<path>.geo.json` and `geckolib/animations/<path>.animation.json`.
#[cfg(any(test, feature = "geckolib"))]
const MODEL: &str = "advanced_ae:armor/quantum_armor";
#[cfg(any(test, feature = "geckolib"))]
const IDLE: &str = "animation.quantum_armor.idle";
#[cfg(any(test, feature = "geckolib"))]
const BASE_SPRITE: &str = "advanced_ae:item/quantum_armor";
#[cfg(any(test, feature = "geckolib"))]
const TINT_SPRITE: &str = "advanced_ae:item/quantum_armor_tint";
/// Upstream's default `AAEColor.PURPLE`, fixed: no style screen colours the worn model (D-3).
#[cfg(any(test, feature = "geckolib"))]
const TINT: u32 = 0x7110A5;
/// Upstream shows it only under an Iris shader pack.
#[cfg(any(test, feature = "geckolib"))]
const HUD_BONE: &str = "hud";
/// Shown with the Strength Card installed.
#[cfg(any(test, feature = "geckolib"))]
const BLADE_BONES: [&str; 2] = ["blade_left", "blade_right"];

#[cfg(feature = "geckolib")]
mod gecko {
    use crate::addons::advanced_ae::armor::wire::{CARDS, PIECES, installed};
    use super::{BASE_SPRITE, BLADE_BONES, HUD_BONE, IDLE, MODEL, TINT, TINT_SPRITE};
    use crate::api::player::{PlayerHooks, register_player_hooks};
    use geckolib::renderer::{ArmorSegment, submit_bone_subtree, sync_armor_bones_to_humanoid};
    use geckolib::{
        AnimatableInstanceCache, AnimationController, AnimationProcessor, BakedAnimations, BakedGeoModel, BoneSnapshots,
        DataTicket, GeoRenderState, PlayState, RawAnimation,
    };
    use mod_api::{
        ArmorLayerPass, ArmorLayerSlot, BlockEntityDrawContext, EntityLayers, EntityRenderLayer, EntityRenderState, FrameModel, ItemKey,
        ItemStack, LayerTarget, RegisterEntityLayersEvent, Registrar, StockLayer, StockLayerDraw,
    };
    use std::collections::HashMap;
    use std::sync::{Arc, OnceLock, PoisonError};

    /// In `PIECES` order.
    const SLOTS: [ArmorLayerSlot; 4] = [ArmorLayerSlot::Head, ArmorLayerSlot::Chest, ArmorLayerSlot::Legs, ArmorLayerSlot::Feet];
    /// `AvatarRenderer.scale`, which the engine leaves out of a layer's frame.
    const AVATAR_SCALE: f32 = 0.9375;
    const FULL_SET: DataTicket<bool> = DataTicket::new("advanced_ae:full_quantum_set");

    static ITEMS: OnceLock<[ItemKey; 4]> = OnceLock::new();

    pub(super) fn register(r: &mut dyn Registrar) {
        ITEMS.get_or_init(|| PIECES.map(|(id, _, _)| r.item_key(id)));
        register_player_hooks(&ArmorHooks);
    }

    struct ArmorHooks;

    impl PlayerHooks for ArmorHooks {
        fn entity_layers(&self, event: &mut RegisterEntityLayersEvent<'_>) {
            add_layers(&mut *event.layers, *ITEMS.get().expect("register stored the armor items"));
        }
    }

    /// One layer for each armor slot of every renderer that draws stock armor, in place of that stock armor.
    fn add_layers(renderers: &mut dyn EntityLayers, set: [ItemKey; 4]) {
        let pieces = |scale| std::array::from_fn::<_, 4, _>(|i| Arc::new(ArmorLayer::new(i, set, scale)));
        let (avatar, mob) = (pieces(AVATAR_SCALE), pieces(1.0));
        let players = renderers.player_models().iter().map(|&model| (LayerTarget::Player(model), &avatar));
        let entities = renderers.entity_types().iter().map(|kind| {
            let layers = if kind == "minecraft:mannequin" { &avatar } else { &mob };
            (LayerTarget::Entity(kind.clone()), layers)
        });
        let targets: Vec<_> = players.chain(entities).collect();
        for (target, layers) in targets {
            let stock = renderers.stock_layers(&target).to_vec();
            for (slot, layer) in SLOTS.into_iter().zip(layers) {
                let passes: Vec<_> =
                    stock.iter().copied().filter(|l| matches!(l, StockLayer::Armor(s, _) if *s == slot)).collect();
                // The game logs a refused target; hiding only after the add leaves its stock armor alone.
                if passes.is_empty() || renderers.add(target.clone(), layer.clone()).is_err() {
                    continue;
                }
                for pass in passes {
                    let hidden = renderers.hide(target.clone(), pass);
                    debug_assert_eq!(hidden, Ok(()));
                }
            }
        }
    }

    /// Not GeckoLib's `GeoArmorLayer`: it draws back to front at this pin and can hide no bone.
    struct ArmorLayer {
        piece: usize,
        set: [ItemKey; 4],
        scale: f32,
        idle: Arc<AnimatableInstanceCache>,
    }

    impl ArmorLayer {
        fn new(piece: usize, set: [ItemKey; 4], scale: f32) -> Self {
            let idle = Arc::new(AnimatableInstanceCache::new());
            geckolib::runtime().register_instance_cache(&idle);
            Self { piece, set, scale, idle }
        }

        fn animate(&self, animations: &BakedAnimations, entity: &EntityRenderState, bones: &mut BoneSnapshots) {
            let age = f64::from(entity.age);
            let full = SLOTS.into_iter().zip(self.set).all(|(slot, item)| entity.worn_equipment(slot).is_some_and(|s| s.item() == item));
            let mut state = GeoRenderState::new(age, entity.partial, 0);
            state.add_data(FULL_SET, full);
            let manager = self.idle.manager_for(i64::from(entity.id), |m| m.add_controller(idle_controller()));
            let mut manager = manager.lock().unwrap_or_else(PoisonError::into_inner);
            let first = manager.mark_rendered_at(age);
            for controller in manager.controllers_mut() {
                let playing = controller.extract_state(age, first, entity.partial, false, &state, HashMap::new(), |name| {
                    animations.get(name).cloned()
                });
                if let Some(playing) = playing {
                    AnimationProcessor::apply_controller_state_with_life_time(&playing, bones, Some(age / 20.0));
                }
            }
        }

        fn draw_piece(
            &self,
            model: &BakedGeoModel,
            animations: &BakedAnimations,
            entity: &EntityRenderState,
            body: Option<&dyn FrameModel>,
            worn: &ItemStack,
            draw: &mut dyn BlockEntityDrawContext,
        ) {
            let slot = SLOTS[self.piece];
            let mut bones = BoneSnapshots::from_model(model);
            // Every bone the idle loop moves hangs from the chestplate's.
            if slot == ArmorLayerSlot::Chest {
                self.animate(animations, entity, &mut bones);
            }
            if let Some(body) = body {
                sync_armor_bones_to_humanoid(slot, body, &mut bones);
            }
            let strength = installed(worn).iter().any(|(card, _)| CARDS[*card].key == "STRENGTH");
            let hidden = std::iter::once(HUD_BONE).chain(BLADE_BONES.into_iter().filter(|_| !strength));
            for name in hidden {
                if let Some(bone) = bones.get_mut(name) {
                    bone.hidden = true;
                }
            }
            let scale = self.scale * entity.living.map_or(1.0, |living| living.scale);
            draw.push();
            draw.scale([scale; 3]);
            // `GeoArmorRenderer`'s base turn: baked geometry faces -z, a layer's frame +z.
            draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
            for segment in ArmorSegment::for_slot(slot) {
                if let Some(root) = model.get_bone_index(segment.default_bone_name()) {
                    submit_bone_subtree(model, root, &bones, BASE_SPRITE, 0xFF_FFFF, draw);
                    submit_bone_subtree(model, root, &bones, TINT_SPRITE, TINT, draw);
                }
            }
            draw.pop();
        }
    }

    /// `QuantumArmorBase.registerControllers`: the idle loop, blended over 20 ticks, while the full set is worn.
    fn idle_controller() -> AnimationController {
        AnimationController::new("idle", 20, |test| {
            test.set_animation(RawAnimation::begin().then_loop(IDLE));
            if test.get_data(FULL_SET) == Some(&true) { PlayState::Continue } else { PlayState::Stop }
        })
    }

    impl EntityRenderLayer for ArmorLayer {
        fn submit(
            &self,
            entity: &EntityRenderState,
            body: Option<&dyn FrameModel>,
            draw: &mut dyn BlockEntityDrawContext,
            stock: &mut dyn StockLayerDraw,
        ) -> Result<(), String> {
            let slot = SLOTS[self.piece];
            let Some(worn) = entity.worn_equipment(slot) else { return Ok(()) };
            if worn.item() != self.set[self.piece] {
                // A pass this renderer never listed was not hidden, and refuses.
                for pass in [ArmorLayerPass::Base, ArmorLayerPass::Glint, ArmorLayerPass::Trim] {
                    let _ = stock.draw_stock_layer(StockLayer::Armor(slot, pass));
                }
                return Ok(());
            }
            let cache = geckolib::runtime().cache();
            let model = cache.get_model(MODEL).ok_or_else(|| format!("geo model {MODEL} is not loaded"))?;
            let animations = cache.get_animations(MODEL).ok_or_else(|| format!("animations {MODEL} are not loaded"))?;
            self.draw_piece(&model, &animations, entity, body, worn, draw);
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use crate::addons::advanced_ae::armor::wire::{Installed, set_installed};
        use super::*;
        use geckolib::{parse_animations_json, parse_geometry_json};
        use mod_api::PlayerModel;

        const GEO: &str = include_str!("../../../../assets/advanced_ae/geckolib/models/armor/quantum_armor.geo.json");
        const ANIMATION: &str =
            include_str!("../../../../assets/advanced_ae/geckolib/animations/armor/quantum_armor.animation.json");

        /// Records each quad's sprite, tint and corner centre in the layer's frame.
        struct Recorder {
            poses: Vec<[[f32; 4]; 3]>,
            quads: Vec<(String, u32, [f32; 3])>,
        }

        impl Recorder {
            fn new() -> Self {
                Self { poses: vec![[[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]], quads: Vec::new() }
            }

            fn apply(&mut self, m: [[f32; 4]; 3]) {
                let top = self.poses.last_mut().unwrap();
                *top = top.map(|row| {
                    std::array::from_fn(|c| (0..3).map(|k| row[k] * m[k][c]).sum::<f32>() + if c == 3 { row[3] } else { 0.0 })
                });
            }

            fn count(&self, sprite: &str) -> usize {
                self.quads.iter().filter(|q| q.0 == sprite).count()
            }
        }

        impl BlockEntityDrawContext for Recorder {
            fn push(&mut self) {
                self.poses.push(*self.poses.last().unwrap());
            }
            fn pop(&mut self) {
                self.poses.pop();
            }
            fn translate(&mut self, [x, y, z]: [f32; 3]) {
                self.apply([[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z]]);
            }
            fn scale(&mut self, [x, y, z]: [f32; 3]) {
                self.apply([[x, 0.0, 0.0, 0.0], [0.0, y, 0.0, 0.0], [0.0, 0.0, z, 0.0]]);
            }
            fn rotate_about(&mut self, [x, y, z]: [f32; 3], degrees: f32, pivot: [f32; 3]) {
                assert_eq!(pivot, [0.0; 3]);
                let (s, c) = degrees.to_radians().sin_cos();
                let t = 1.0 - c;
                self.apply([
                    [t * x * x + c, t * x * y - s * z, t * x * z + s * y, 0.0],
                    [t * x * y + s * z, t * y * y + c, t * y * z - s * x, 0.0],
                    [t * x * z - s * y, t * y * z + s * x, t * z * z + c, 0.0],
                ]);
            }
            fn quad(&mut self, sprite: &str, corners: [[f32; 3]; 4], _uv: [f32; 4], tint: u32) -> bool {
                let centre: [f32; 3] = std::array::from_fn(|a| corners.iter().map(|c| c[a]).sum::<f32>() / 4.0);
                let at = self.poses.last().unwrap().map(|r| r[0] * centre[0] + r[1] * centre[1] + r[2] * centre[2] + r[3]);
                self.quads.push((sprite.to_owned(), tint, at));
                true
            }
        }

        #[derive(Default)]
        struct Stock(Vec<StockLayer>);

        impl StockLayerDraw for Stock {
            fn draw_stock_layer(&mut self, layer: StockLayer) -> Result<(), String> {
                self.0.push(layer);
                Ok(())
            }
        }

        fn set() -> [ItemKey; 4] {
            [1, 2, 3, 4].map(mod_api::__private::parts_installation::item_key)
        }

        fn wearing(id: u32, age: f32, worn: [Option<ItemStack>; 4]) -> EntityRenderState {
            mod_api::__private::built::EntityRenderState {
                id,
                partial: 0.0,
                age,
                yaw: 0.0,
                pitch: 0.0,
                position: [0.0; 3],
                size: [0.6, 1.8],
                eye_height: 1.62,
                distance_to_camera_sq: 1.0,
                living: None,
                tnt_fuse: None,
                orb_value: None,
                painting: None,
                item_frame: None,
                attachments: None,
                equipment: Some(Box::new(worn)),
            }
            .into()
        }

        fn full() -> [Option<ItemStack>; 4] {
            set().map(|item| Some(ItemStack::of(item)))
        }

        fn drawn(piece: usize, scale: f32, worn: ItemStack) -> Recorder {
            let model = parse_geometry_json(GEO).unwrap();
            let animations = parse_animations_json(ANIMATION).unwrap();
            let mut draw = Recorder::new();
            let layer = ArmorLayer::new(piece, set(), scale);
            layer.draw_piece(&model, &animations, &wearing(1, 0.0, full()), None, &worn, &mut draw);
            draw
        }

        #[test]
        fn the_model_holds_every_bone_the_layer_names_and_the_idle_loop_stays_on_the_chest() {
            let model = parse_geometry_json(GEO).unwrap();
            let segments = SLOTS.into_iter().flat_map(ArmorSegment::for_slot).map(|s| s.default_bone_name());
            for name in segments.chain([HUD_BONE]).chain(BLADE_BONES) {
                assert!(model.get_bone_index(name).is_some(), "{name}");
            }
            let mut chest = vec![model.get_bone_index("armorBody").unwrap()];
            let mut next = 0;
            while next < chest.len() {
                chest.extend(model.bones[chest[next]].children.iter().copied());
                next += 1;
            }
            let animations = parse_animations_json(ANIMATION).unwrap();
            let idle = animations.get(IDLE).unwrap();
            assert!(!idle.bone_animations.is_empty());
            for bone in &idle.bone_animations {
                assert!(chest.contains(&model.get_bone_index(&bone.bone_name).unwrap()), "{}", bone.bone_name);
            }
        }

        #[test]
        fn each_piece_draws_the_base_and_the_purple_tint() {
            for (piece, item) in set().into_iter().enumerate() {
                let draw = drawn(piece, 1.0, ItemStack::of(item));
                assert!(draw.count(BASE_SPRITE) > 0, "{piece}");
                assert_eq!(draw.count(BASE_SPRITE), draw.count(TINT_SPRITE), "{piece}");
                assert!(draw.quads.iter().all(|q| q.1 == if q.0 == TINT_SPRITE { TINT } else { 0xFF_FFFF }), "{piece}");
            }
        }

        #[test]
        fn the_front_and_left_of_the_model_face_the_entitys_front_and_left() {
            let front_left = parse_geometry_json(
                r#"{"format_version": "1.12.0", "minecraft:geometry": [{
                    "description": {"identifier": "geometry.t", "texture_width": 16, "texture_height": 16},
                    "bones": [{"name": "armorBody", "pivot": [0, 24, 0],
                        "cubes": [{"origin": [3, 16, -6], "size": [1, 1, 1], "uv": [0, 0]}]}]}]}"#,
            )
            .unwrap();
            let animations = parse_animations_json(ANIMATION).unwrap();
            let mut draw = Recorder::new();
            let layer = ArmorLayer::new(1, set(), AVATAR_SCALE);
            layer.draw_piece(&front_left, &animations, &wearing(1, 0.0, full()), None, &ItemStack::of(set()[1]), &mut draw);
            assert!(!draw.quads.is_empty());
            for (_, _, [x, y, z]) in &draw.quads {
                assert!(*x > 0.0 && *z > 0.0, "{x} {z}");
                assert!((*y - AVATAR_SCALE * 16.5 / 16.0).abs() <= AVATAR_SCALE / 32.0 + 1e-5, "{y}");
            }
            assert_eq!(draw.poses.len(), 1);
        }

        #[test]
        fn the_hud_stays_hidden_and_the_blades_follow_the_strength_card() {
            let model = parse_geometry_json(GEO).unwrap();
            let faces = |name: &str| {
                let bone = &model.bones[model.get_bone_index(name).unwrap()];
                bone.cubes.iter().map(|c| c.quads.iter().flatten().count()).sum::<usize>()
            };
            assert_eq!(drawn(0, 1.0, ItemStack::of(set()[0])).count(BASE_SPRITE), faces("armorHead"));
            let mut strong = ItemStack::of(set()[1]);
            let card = CARDS.iter().position(|c| c.key == "STRENGTH").unwrap();
            set_installed(&mut strong, card, Some(Installed::fresh(card)));
            let blades: usize = BLADE_BONES.into_iter().map(faces).sum();
            assert!(blades > 0);
            let bare = drawn(1, 1.0, ItemStack::of(set()[1])).count(BASE_SPRITE);
            assert_eq!(drawn(1, 1.0, strong).count(BASE_SPRITE), bare + blades);
        }

        #[test]
        fn the_idle_loop_plays_only_with_the_full_set() {
            let model = parse_geometry_json(GEO).unwrap();
            let animations = parse_animations_json(ANIMATION).unwrap();
            let sway = |worn: [Option<ItemStack>; 4]| {
                let layer = ArmorLayer::new(1, set(), 1.0);
                let mut most = 0.0_f32;
                for tick in 0..80 {
                    let mut bones = BoneSnapshots::from_model(&model);
                    layer.animate(&animations, &wearing(9, tick as f32, worn.clone()), &mut bones);
                    most = most.max(bones.get("scarf").unwrap().rotation.x.abs());
                }
                most
            };
            assert!(sway(full()) > 4.0_f32.to_radians());
            let mut bootless = full();
            bootless[3] = None;
            assert_eq!(sway(bootless), 0.0);
        }

        #[test]
        fn other_armor_keeps_every_stock_pass_and_an_empty_slot_draws_nothing() {
            let layer = ArmorLayer::new(1, set(), 1.0);
            let mut other = full();
            other[1] = Some(ItemStack::of(set()[0]));
            let (mut draw, mut stock) = (Recorder::new(), Stock::default());
            layer.submit(&wearing(1, 0.0, other), None, &mut draw, &mut stock).unwrap();
            let passes = [ArmorLayerPass::Base, ArmorLayerPass::Glint, ArmorLayerPass::Trim];
            assert_eq!(stock.0, passes.map(|p| StockLayer::Armor(ArmorLayerSlot::Chest, p)));
            let mut empty = Stock::default();
            layer.submit(&wearing(1, 0.0, [None, None, None, None]), None, &mut draw, &mut empty).unwrap();
            assert!(empty.0.is_empty() && draw.quads.is_empty());
        }

        struct Renderers {
            types: Vec<String>,
            armored: Vec<StockLayer>,
            added: Vec<LayerTarget>,
            hidden: Vec<(LayerTarget, StockLayer)>,
        }

        impl EntityLayers for Renderers {
            fn entity_types(&self) -> &[String] {
                &self.types
            }
            fn is_living(&self, _: &str) -> bool {
                true
            }
            fn player_models(&self) -> &[PlayerModel] {
                &[PlayerModel::Wide, PlayerModel::Slim]
            }
            fn has_mod_renderer(&self, _: &str) -> bool {
                false
            }
            fn stock_layers(&self, target: &LayerTarget) -> &[StockLayer] {
                if *target == LayerTarget::Entity("minecraft:cow".into()) { &[] } else { &self.armored }
            }
            fn hide(&mut self, target: LayerTarget, layer: StockLayer) -> Result<(), String> {
                self.hidden.push((target, layer));
                Ok(())
            }
            fn add(&mut self, target: LayerTarget, _: Arc<dyn EntityRenderLayer>) -> Result<(), String> {
                self.added.push(target);
                Ok(())
            }
        }

        #[test]
        fn only_renderers_with_stock_armor_get_a_layer_for_each_slot() {
            let armored = SLOTS.map(|s| StockLayer::Armor(s, ArmorLayerPass::Base));
            let mut renderers = Renderers {
                types: vec!["minecraft:armor_stand".into(), "minecraft:cow".into()],
                armored: armored.into_iter().chain([StockLayer::Wings]).collect(),
                added: Vec::new(),
                hidden: Vec::new(),
            };
            add_layers(&mut renderers, set());
            assert_eq!(renderers.added.len(), 12);
            assert_eq!(renderers.hidden.len(), 12);
            assert!(renderers.hidden.iter().all(|(_, l)| armored.contains(l)));
            assert!(!renderers.added.contains(&LayerTarget::Entity("minecraft:cow".into())));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::{self, Value};

    #[test]
    fn the_shipped_geo_and_animation_json_declare_what_the_renderer_names() {
        let path = MODEL.split_once(':').unwrap().1;
        assert_eq!(path, "armor/quantum_armor");
        let geo: Value = serde_json::from_str(include_str!(
            "../../../../assets/advanced_ae/geckolib/models/armor/quantum_armor.geo.json"
        ))
        .unwrap();
        let bones = geo["minecraft:geometry"][0]["bones"].as_array().unwrap();
        for name in ["armorHead", "armorBody", "armorLeftArm", "armorRightArm", "armorLeftLeg", "armorRightLeg"]
            .into_iter()
            .chain(["armorLeftBoot", "armorRightBoot", HUD_BONE])
            .chain(BLADE_BONES)
        {
            assert!(bones.iter().any(|b| b["name"] == name), "{name}");
        }
        let animation: Value = serde_json::from_str(include_str!(
            "../../../../assets/advanced_ae/geckolib/animations/armor/quantum_armor.animation.json"
        ))
        .unwrap();
        assert_eq!(animation["animations"][IDLE]["loop"], true);
    }

    #[test]
    fn the_worn_textures_are_the_64_pixel_sprites() {
        let textures: [(&str, &[u8]); 2] = [
            (BASE_SPRITE, include_bytes!("../../../../assets/advanced_ae/textures/item/quantum_armor.png")),
            (TINT_SPRITE, include_bytes!("../../../../assets/advanced_ae/textures/item/quantum_armor_tint.png")),
        ];
        for (sprite, png) in textures {
            assert!(sprite.starts_with("advanced_ae:item/"));
            assert_eq!(&png[1..4], b"PNG");
            assert_eq!(png[16..24], [0, 0, 0, 64, 0, 0, 0, 64], "{sprite}");
        }
        assert_eq!(TINT, 0x7110A5);
    }
}
