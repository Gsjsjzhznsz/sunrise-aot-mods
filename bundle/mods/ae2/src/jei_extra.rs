//! AE2's recipe categories and terminal integration for Sunrise's built-in JEI.

use std::sync::Arc;

use jei::api::*;
use mod_api::{
    serde_json::{self, Value},
    *,
};

const INSCRIBER_ARROW: Rect2i = Rect2i::new(82, 39, 26, 16);

const CATEGORIES: [&str; 6] = [
    include_str!("../assets/ae2/jei/categories/certus_growth.json"),
    include_str!("../assets/ae2/jei/categories/charger.json"),
    include_str!("../assets/ae2/jei/categories/condenser.json"),
    include_str!("../assets/ae2/jei/categories/entropy.json"),
    include_str!("../assets/ae2/jei/categories/inscriber.json"),
    include_str!("../assets/ae2/jei/categories/transform.json"),
];

pub(crate) struct Plugin {
    categories: Vec<Arc<Category>>,
    crafting_terminals: Vec<ItemStack>,
    facades: Vec<(ItemStack, String)>,
}

fn item(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, count)
}

impl Plugin {
    pub(crate) fn new(host: &dyn ClientHost) -> Self {
        let categories = CATEGORIES
            .iter()
            .map(|source| {
                let definition: Value =
                    serde_json::from_str(source).expect("valid AE2 JEI category");
                Arc::new(Category {
                    icon: definition["icon"].as_str().and_then(|id| item(host, id, 1)),
                    catalysts: entries(&definition["catalysts"])
                        .filter_map(|value| item(host, value.as_str()?, 1))
                        .collect(),
                    definition,
                })
            })
            .chain(std::iter::once(Arc::new(Category {
                definition: serde_json::json!({
                    "id": "ae2:attunement",
                    "title": "ae2.rei_jei_integration.p2p_tunnel_attunement",
                    "size": [140, 44],
                    "arrow": [26, 1],
                    "slots": [
                        {"x":1,"y":1,"role":"input","path":"input"},
                        {"x":60,"y":1,"role":"output","path":"result"}
                    ]
                }),
                icon: item(host, "ae2:me_p2p_tunnel", 1),
                catalysts: Vec::new(),
            })))
            .collect();
        let crafting_terminals = ["ae2:crafting_terminal", crate::wireless::WCT]
            .into_iter()
            .filter_map(|id| item(host, id, 1))
            .collect();
        let facades = crate::jei_facades::list(host)
            .into_iter()
            .filter_map(|(components, name)| {
                let json: Value = serde_json::from_str(&components).ok()?;
                let block = json["minecraft:custom_data"]["item"].as_str()?;
                let model = json["minecraft:item_model"].as_str()?;
                let mut stack = item(host, crate::jei_facades::FACADE, 1)?;
                let mut patch = Compound::new();
                let mut custom_data = Compound::new();
                custom_data.insert(
                    crate::util::java("item"),
                    Tag::String(crate::util::java(block)),
                );
                patch.insert(
                    crate::util::java("minecraft:custom_data"),
                    Tag::Compound(custom_data),
                );
                patch.insert(
                    crate::util::java("minecraft:item_model"),
                    Tag::String(crate::util::java(model)),
                );
                let _ = stack.set_components(patch);
                Some((stack, name))
            })
            .collect();
        Self {
            categories,
            crafting_terminals,
            facades,
        }
    }
}

impl JeiPlugin for Plugin {
    fn plugin_uid(&self) -> String {
        "ae2:jei".to_owned()
    }

    fn register_categories(&self, registration: &mut CategoryRegistration) {
        for category in &self.categories {
            registration.add_category(category.clone());
        }
    }

    fn register_recipes(&self, host: &dyn ClientHost, registration: &mut RecipeRegistration) {
        for category in &self.categories {
            let kind = category.recipe_type();
            if let Some(recipe_type) = category.definition["recipe_type"].as_str() {
                for recipe in host.recipes_of_type(recipe_type).iter() {
                    let data = category.card(host, &recipe.json);
                    registration.add_recipe_with_id(kind.clone(), recipe.id.clone(), data);
                }
            } else if kind.as_str() == "ae2:attunement" {
                for recipe in attunement(host) {
                    registration.add_recipes(kind.clone(), [recipe]);
                }
            } else {
                for recipe in entries(&category.definition["recipes"]) {
                    registration.add_recipes(kind.clone(), [category.card(host, recipe)]);
                }
            }
        }

        for (items, lines) in INFO {
            let inputs: Vec<_> = items.iter().filter_map(|id| item(host, id, 1)).collect();
            if inputs.is_empty() {
                continue;
            }
            for line in *lines {
                registration.add_recipes(
                    RecipeTypeId::new("jei:information"),
                    [jei::vanilla::SimpleRecipeData {
                        id: None,
                        inputs: vec![inputs.clone()],
                        outputs: Vec::new(),
                        shapeless: false,
                        width: 0,
                        height: 0,
                        experience: None,
                        cooking_time: None,
                        note: Some(Text::literal(
                            host.translate(line).unwrap_or_else(|| (*line).to_owned()),
                        )),
                    }],
                );
            }
        }
    }

    fn register_recipe_catalysts(&self, registration: &mut CatalystRegistration) {
        for category in &self.categories {
            for stack in &category.catalysts {
                registration.add_item_catalyst(category.recipe_type(), stack.clone());
            }
        }
        for stack in &self.crafting_terminals {
            registration.add_item_catalyst(RecipeTypeId::new("minecraft:crafting"), stack.clone());
        }
    }

    fn register_item_subtypes(&self, registration: &mut SubtypeRegistration<'_>) {
        registration.register_item_subtype(crate::jei_facades::FACADE, Arc::new(FacadeSubtype));
    }

    fn register_extra_ingredients(&self, registration: &mut ExtraIngredientRegistration) {
        registration.add_extra_item_stacks(self.facades.iter().map(|(stack, _)| stack.clone()));
    }

    fn register_ingredient_aliases(&self, registration: &mut AliasRegistration) {
        for (stack, name) in &self.facades {
            registration.add_alias(TypedIngredient::item(stack.clone()), name.clone());
        }
    }

    fn register_gui_handlers(&self, registration: &mut GuiHandlerRegistration) {
        registration.add_recipe_click_area(
            crate::machines::INSCRIBER,
            INSCRIBER_ARROW,
            vec![RecipeTypeId::new(crate::machines::INSCRIBER)],
        );
    }

    fn register_recipe_transfer_handlers(&self, registration: &mut TransferRegistration) {
        for category in crate::transfer::JEI_CATEGORIES {
            registration.add_transfer_handler(Arc::new(Transfer(
                "ae2:pattern_encoding_terminal",
                category,
            )));
        }
        for menu in ["ae2:crafting_terminal", crate::wireless::WCT] {
            registration.add_transfer_handler(Arc::new(Transfer(menu, "minecraft:crafting")));
        }
    }
}

const INFO: &[(&[&str], &[&str])] = &[
    (
        &[
            "ae2:silicon_press",
            "ae2:logic_processor_press",
            "ae2:calculation_processor_press",
            "ae2:engineering_processor_press",
        ],
        &["gui.ae2.inWorldCraftingPresses"],
    ),
    (
        &["ae2:certus_quartz_crystal"],
        &["gui.ae2.CertusQuartzObtain"],
    ),
    (
        &["ae2:flawless_budding_quartz"],
        &["ae2.rei_jei_integration.flawless_budding_quartz_description"],
    ),
    (
        &[
            "ae2:flawed_budding_quartz",
            "ae2:chipped_budding_quartz",
            "ae2:damaged_budding_quartz",
        ],
        &[
            "ae2.rei_jei_integration.imperfect_budding_quartz_decays",
            "ae2.rei_jei_integration.budding_quartz_creation_and_worldgen",
        ],
    ),
    (
        &["ae2:crank"],
        &["ae2.rei_jei_integration.crank_description"],
    ),
];

struct FacadeSubtype;

impl SubtypeInterpreter for FacadeSubtype {
    fn subtype_uid(&self, ingredient: &TypedIngredient, _context: UidContext) -> Option<String> {
        crate::jei_facades::facade_block(ingredient.as_item()?)
    }
}

struct Transfer(&'static str, &'static str);

impl RecipeTransferHandler for Transfer {
    fn menu_type(&self) -> Option<&str> {
        Some(self.0)
    }
    fn recipe_type(&self) -> RecipeTypeId {
        RecipeTypeId::new(self.1)
    }

    fn check_transfer(
        &self,
        _host: &mut dyn ClientHost,
        recipe: &RegisteredRecipe,
        _slots: &[RecipeSlot],
    ) -> Result<(), RecipeTransferError> {
        recipe
            .id
            .as_ref()
            .map(|_| ())
            .ok_or(RecipeTransferError::Internal)
    }

    fn transfer(
        &self,
        host: &mut dyn ClientHost,
        recipe: &RegisteredRecipe,
        _slots: &[RecipeSlot],
        max_transfer: bool,
    ) -> Result<(), RecipeTransferError> {
        let id = recipe.id.as_deref().ok_or(RecipeTransferError::Internal)?;
        host.transfer_recipe_id(id, max_transfer);
        Ok(())
    }
}

struct Category {
    definition: Value,
    icon: Option<ItemStack>,
    catalysts: Vec<ItemStack>,
}

#[derive(Default)]
struct Card {
    slots: Vec<RecipeSlot>,
    labels: Vec<([f32; 2], Text)>,
}

fn entries(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn number(value: &Value) -> i32 {
    value.as_i64().unwrap_or_default() as i32
}

fn stack_choices(host: &dyn Host, value: &Value) -> Vec<ItemStack> {
    if let Some(id) = value["id"].as_str() {
        let count = value["count"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(1);
        return item(host, id, count).into_iter().collect();
    }
    let mut ids: Vec<_> = crate::world::ingredient_ids(host, value)
        .into_iter()
        .collect();
    ids.sort_unstable();
    ids.iter().filter_map(|id| item(host, id, 1)).collect()
}

impl Category {
    fn card(&self, host: &dyn ClientHost, recipe: &Value) -> Card {
        let mut card = Card::default();
        for slot in entries(&self.definition["slots"]) {
            let Some(path) = slot["path"].as_str() else {
                continue;
            };
            let value = path.split('.').fold(recipe, |v, field| &v[field]);
            if value.is_null() {
                continue;
            }
            let role = match slot["role"].as_str() {
                Some("output") => RecipeIngredientRole::Output,
                Some("input") => RecipeIngredientRole::Input,
                _ => RecipeIngredientRole::RenderOnly,
            };
            let columns = number(&slot["columns"]);
            let values: Vec<&Value> = match value.as_array() {
                Some(list) if columns > 0 => list.iter().collect(),
                _ => vec![value],
            };
            let limit = slot["max"].as_u64().unwrap_or(u64::MAX);
            let step = number(&slot["step"]);
            for (index, value) in values.into_iter().take(limit as usize).enumerate() {
                let columns = columns.max(1);
                let index = index as i32;
                let x = number(&slot["x"]) + index % columns * step;
                let y = number(&slot["y"]) + index / columns * step;
                let mut entry = RecipeSlot::new(role, x, y);
                entry.add_item_stacks(stack_choices(host, value));
                if !entry.ingredients.is_empty() {
                    card.slots.push(entry);
                }
            }
        }
        for line in entries(&self.definition["texts"]) {
            let mut label = line["text"].as_str().unwrap_or_default().to_owned();
            for (index, source) in entries(&line["args"]).enumerate() {
                let value = recipe[source.as_str().unwrap_or_default()]
                    .as_str()
                    .unwrap_or_default();
                let translate =
                    entries(&line["tr_args"]).any(|arg| arg.as_u64() == Some(index as u64));
                let value = if translate {
                    host.translate(value).unwrap_or_else(|| value.to_owned())
                } else {
                    value.to_owned()
                };
                label = label.replacen("%s", &value, 1);
            }
            card.labels.push((
                [number(&line["x"]) as f32, number(&line["y"]) as f32],
                Text::literal(label),
            ));
        }
        card
    }
}

impl RecipeCategory for Category {
    fn recipe_type(&self) -> RecipeTypeId {
        RecipeTypeId::new(self.definition["id"].as_str().expect("AE2 category id"))
    }

    fn title(&self) -> Text {
        Text::translate(
            self.definition["title"]
                .as_str()
                .expect("AE2 category title"),
            vec![],
        )
    }

    fn width(&self) -> i32 {
        number(&self.definition["size"][0])
    }
    fn height(&self) -> i32 {
        number(&self.definition["size"][1])
    }

    fn icon(&self) -> Option<CategoryIcon> {
        self.icon
            .clone()
            .map(|stack| CategoryIcon::Ingredient(TypedIngredient::item(stack)))
    }

    fn set_recipe(
        &self,
        builder: &mut RecipeLayoutBuilder,
        recipe: &RegisteredRecipe,
        _focuses: &FocusGroup,
    ) {
        if let Some(card) = recipe.downcast_ref::<Card>() {
            builder.slots.clone_from(&card.slots);
        }
    }

    fn draw(
        &self,
        recipe: &RegisteredRecipe,
        _slots: &[RecipeSlot],
        draw: &mut dyn DrawContext,
        origin: [f32; 2],
        _mouse: [f32; 2],
        gui_ticks: i32,
    ) {
        let bg = &self.definition["background"];
        if let Some(sprite) = bg["sprite"].as_str() {
            let uv = std::array::from_fn(|i| number(&bg["uv"][i]) as f32);
            crate::screens::spr(draw, sprite, origin, [0.0, 0.0], uv);
        }
        // The inscriber's progress strip fills upward, as specified by its category.
        for animation in entries(&self.definition["animations"]) {
            let Some(sprite) = animation["sprite"].as_str() else {
                continue;
            };
            let [u, v, width, height] = std::array::from_fn(|i| number(&animation["uv"][i]));
            let duration = number(&animation["ticks"]).max(1);
            let filled = gui_ticks.rem_euclid(duration) * height / duration;
            let offset = height - filled;
            if filled > 0 {
                crate::screens::spr(
                    draw,
                    sprite,
                    origin,
                    [
                        number(&animation["x"]) as f32,
                        (number(&animation["y"]) + offset) as f32,
                    ],
                    [u as f32, (v + offset) as f32, width as f32, filled as f32],
                );
            }
        }
        if let Some(arrow) = self.definition["arrow"].as_array() {
            draw.text(
                "->",
                [
                    origin[0] + number(&arrow[0]) as f32,
                    origin[1] + number(&arrow[1]) as f32,
                ],
                0xff555555,
                false,
            );
        }
        if let Some(card) = recipe.downcast_ref::<Card>() {
            for ([x, y], label) in &card.labels {
                let _ = draw.text_with_font(
                    &Identifier::parse("minecraft:default").unwrap(),
                    label,
                    [origin[0] + x, origin[1] + y],
                    0xff555555,
                    false,
                );
            }
        }
    }
}

pub(crate) fn inscriber_tooltip(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    screen: &ScreenView<'_>,
) {
    if screen.menu == Some(crate::machines::INSCRIBER)
        && INSCRIBER_ARROW.contains(
            screen.mouse[0] - screen.rect[0],
            screen.mouse[1] - screen.rect[1],
        )
    {
        let label = crate::screens::tr(host, "jei.tooltip.show.recipes", "Show Recipes");
        let _ = draw.gui_tooltip(&[Text::literal(label)], screen.mouse);
    }
}

pub(crate) fn sync_search() {
    let text = jei::gui::client_state()
        .lock()
        .ok()
        .map(|state| state.search_text.clone());
    if let Some(text) = text {
        crate::screens::external_search(text);
        if let Some(out) = crate::screens::external_out()
            && let Ok(mut state) = jei::gui::client_state().lock()
        {
            state.set_search_text(&out);
        }
    }
}

pub(crate) fn lookup(
    host: &mut dyn ClientHost,
    screen: &ScreenView<'_>,
    key: &str,
    mods: u32,
) -> bool {
    let modifiers = ClientModifiers::new(mods);
    let matches = |name, fallback| {
        if let Ok(mapping) = host.mod_key_mapping("jei", name)
            && let Ok((bound_key, bound_mods)) = mapping.binding(host)
        {
            return bound_key == key
                && (modifiers.bits & bound_mods.bits) == bound_mods.bits
                && (bound_mods.bits != 0 || !modifiers.control());
        }
        key == fallback && !modifiers.control()
    };
    let uses = matches(jei::gui::KEY_SHOW_USES, "key.keyboard.u");
    if !uses && !matches(jei::gui::KEY_SHOW_RECIPE, "key.keyboard.r") {
        return false;
    }
    let Some((id, _)) = crate::wireless::hovered_stack(host, screen) else {
        return false;
    };
    let Some(stack) = item(host, &id, 1) else {
        return false;
    };
    let ingredient = TypedIngredient::item(stack);
    let focus = if uses {
        Focus::input(ingredient)
    } else {
        Focus::output(ingredient)
    };
    jei::gui::open_focus(host, focus, screen.id, screen.menu)
}

/// The tunnels, as InitP2PAttunements and the `ae2:p2p_attunements/*` tags give them.
const TUNNELS: [&str; 6] = [
    "me_p2p_tunnel",
    "item_p2p_tunnel",
    "fluid_p2p_tunnel",
    "redstone_p2p_tunnel",
    "light_p2p_tunnel",
    "fe_p2p_tunnel",
];

/// The items with an energy (or fluid) storage that attune a tunnel by their API (InitP2PAttunements.ENERGY / FLUID),
/// as `parts::attunement` knows them.
fn api_items(kind: &str) -> Vec<String> {
    match kind {
        "fe_p2p_tunnel" => {
            let mut v: Vec<String> = [
                "entropy_manipulator",
                "color_applicator",
                "matter_cannon",
                "charged_staff",
                "wireless_terminal",
                "wireless_crafting_terminal",
                "energy_cell",
                "dense_energy_cell",
                "creative_energy_cell",
            ]
            .iter()
            .map(|n| format!("ae2:{n}"))
            .collect();
            for size in ["1k", "4k", "16k", "64k", "256k"] {
                v.push(format!("ae2:portable_item_cell_{size}"));
                v.push(format!("ae2:portable_fluid_cell_{size}"));
            }
            v
        }
        "fluid_p2p_tunnel" => vec![
            "minecraft:bucket".into(),
            "minecraft:water_bucket".into(),
            "minecraft:lava_bucket".into(),
        ],
        _ => Vec::new(),
    }
}

fn tag_items(host: &dyn Host, kind: &str) -> Vec<String> {
    crate::cells::ids(host);
    let tags = host.tags();
    let Ok(id) = Identifier::parse(&format!("ae2:p2p_attunements/{kind}")) else {
        return Vec::new();
    };
    let Some(tag) = tags.key(&id) else {
        return Vec::new();
    };
    // A missing or not-yet-ready tag lists nothing, as the old empty read did.
    let TagMembers::Members(keys) = tags.items(tag.typed::<ItemKey>()) else {
        return Vec::new();
    };
    keys.into_iter()
        .map(|k| crate::cells::key_id(k).to_owned())
        .collect()
}

fn attunement(host: &dyn ClientHost) -> Vec<Card> {
    let mut cards = Vec::new();
    for (kind, label) in [
        ("fe_p2p_tunnel", "gui.ae2.P2PAttunementEnergy"),
        ("fluid_p2p_tunnel", "gui.ae2.P2PAttunementFluid"),
    ] {
        let label = Text::translate(
            "ae2.rei_jei_integration.p2p_api_attunement",
            vec![Text::translate(label, vec![])],
        );
        if let Some(card) = attunement_card(host, kind, api_items(kind), label) {
            cards.push(card);
        }
    }
    for kind in TUNNELS {
        let label = Text::translate("ae2.rei_jei_integration.p2p_tag_attunement", vec![]);
        if let Some(card) = attunement_card(host, kind, tag_items(host, kind), label) {
            cards.push(card);
        }
    }
    cards
}

fn attunement_card(
    host: &dyn ClientHost,
    kind: &str,
    ids: Vec<String>,
    label: Text,
) -> Option<Card> {
    let mut input = RecipeSlot::new(RecipeIngredientRole::Input, 1, 1);
    input.add_item_stacks(ids.iter().filter_map(|id| item(host, id, 1)));
    if input.ingredients.is_empty() {
        return None;
    }
    let mut output = RecipeSlot::new(RecipeIngredientRole::Output, 60, 1);
    output.add_item_stack(item(host, &format!("ae2:{kind}"), 1)?);
    Some(Card {
        slots: vec![input, output],
        labels: vec![([1.0, 24.0], label)],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inscriber_arrow_area() {
        assert!(INSCRIBER_ARROW.contains(82.0, 39.0));
        assert!(INSCRIBER_ARROW.contains(107.9, 54.9));
        assert!(!INSCRIBER_ARROW.contains(108.0, 54.9));
        assert!(!INSCRIBER_ARROW.contains(81.0, 39.0));
    }

    #[test]
    fn energy_items_attune_fe_tunnels() {
        assert!(api_items("fe_p2p_tunnel").contains(&"ae2:portable_item_cell_256k".to_owned()));
        assert_eq!(api_items("fluid_p2p_tunnel").len(), 3);
        assert!(api_items("me_p2p_tunnel").is_empty());
    }
}
