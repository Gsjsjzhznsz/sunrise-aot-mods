//! Jade's provider API for other mods (IWailaPlugin's registrations, as this port has them).
//!
//! Another mod adds lines to the overlay by naming `jade` as an optional dependency in its `sunrise-mod.toml`
//! (`[dependencies] jade = { version = "^26", optional = true }`) and registering its providers from any hook that has
//! a host, behind `mod_api::if_installed!(host, jade, { ... })`. Registering is idempotent, so a mod can do it in each
//! `client_setup` and `server_starting` it gets. See the README's "Provider API" section.
//!
//! Where a provider runs decides what it can read:
//! - a client provider (`register_client`) runs on the client, every frame, with what the client knows: the block
//!   state and the block entity data the server syncs;
//! - a server provider (`register_server`, `register_server_entity`) runs on the server while it answers a player's
//!   request (a few times a second while they look), with the whole world. Its lines travel to that player. Server
//!   text can't be translated where it is made (a server has no language): write [`tr`] markers, which the client
//!   resolves in its own language.
//!
//! Energy, fluids and items need no provider: Jade reads every block's `ENERGY`, `FLUIDS` and `ITEMS` capabilities
//! itself (EnergyStorageProvider, FluidStorageProvider, ItemStorageProvider), so any mod's FE buffer, tank or
//! slots show up. [`hide_storage`] leaves a mod's blocks out of those lines when it draws its own.
use mod_api::*;
use std::sync::Mutex;

/// One of a line's elements (JadeUI.text, item, smallItem, progressArrow, a progress bar, HealthElement, ArmorElement,
/// spacer).
#[derive(Clone, Debug, PartialEq)]
pub enum El {
    /// Text at three quarters (Mod Name: Smaller, ProgressView's label).
    Small(String),
    /// Text, `§` codes and `§#RRGGBB` colours allowed, [`tr`] markers resolved on the client.
    Text(String),
    /// An item's icon: `small` at half size (JadeUI.smallItem), else 16 with its count.
    Item {
        id: String,
        count: u32,
        small: bool,
    },
    /// An item's icon with its component patch (glint, dyed colour, head skin, trims, sherds).
    Stack {
        id: String,
        count: u32,
        small: bool,
        components: Compound,
    },
    /// An item's icon with text drawn where its count would be (ItemView.amountText), e.g. a campfire's cook time;
    /// [`tr`] markers in the text are resolved on the client.
    ItemText {
        id: String,
        text: String,
        components: Option<Compound>,
    },
    /// The progress arrow (JadeUI.progressArrow), 0 to 1.
    Arrow(f32),
    /// A progress bar (energy, ProgressView), 0 to 1, its colour `0xRRGGBB` and the text on it.
    Bar {
        frac: f32,
        color: u32,
        text: String,
    },
    /// A fluid icon drawn via `DrawContext::fluid`.
    Fluid(String),
    /// A fluid progress bar filled with the fluid's own look (`DrawContext::fluid`).
    FluidBar {
        fluid: String,
        frac: f32,
        text: String,
    },
    Hearts {
        health: f32,
        max: f32,
        absorb: f32,
    },
    Armor(f32),
    Space(f32),
    /// Jade's energy icon (`jade:energy`).
    Energy,
    /// The tick or cross after the harvest tool's icon.
    Mark(String),
    /// Not drawn: the box's icon becomes this item (IComponentProvider.getIcon).
    Icon(String),
    /// Not drawn: the box's icon becomes this stack with its component patch.
    StackIcon {
        id: String,
        components: Compound,
    },
    /// Not drawn: a honeycomb over the icon (WaxedProvider.waxedIcon).
    Badge,
    /// Not drawn: the title with `{0}` as what it is now (ITooltip.replace(CORE_OBJECT_NAME, ...)).
    Title(String),
    /// Not drawn: EntityHealthAndArmorProvider's absorption and armour from the server.
    Stats {
        absorb: f32,
        armor: f32,
    },
    /// Not drawn: the priority of the provider that wrote this line (IJadeProvider.getDefaultPriority, TooltipPosition
    /// HEAD -10000, BODY 0, TAIL 10000). The box orders its lines by it as Jade orders its providers; a line without
    /// one is 0. Providers registered with a priority get it on their lines; Jade's own providers carry Java's.
    Priority(i32),
    /// Not drawn: RegistryNameProvider.ForEntity special registry line (gated on `registry_name` + `registry_special`).
    SpecialId(String),
}

/// One line of the box: its elements left to right.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub els: Vec<El>,
}

impl Line {
    /// A line of text.
    pub fn text(t: impl Into<String>) -> Self {
        Self {
            els: vec![El::Text(t.into())],
        }
    }
    pub fn new() -> Self {
        Self::default()
    }
    /// The line with one more element.
    pub fn with(mut self, e: El) -> Self {
        self.els.push(e);
        self
    }
    /// An item's icon with its count.
    pub fn item(id: &str, count: u32) -> El {
        El::Item {
            id: id.to_owned(),
            count,
            small: false,
        }
    }
    /// An item's small icon (JadeUI.smallItem).
    pub fn small(id: &str) -> El {
        El::Item {
            id: id.to_owned(),
            count: 1,
            small: true,
        }
    }
    /// An item's icon with optional component patch.
    pub fn item_with(id: &str, count: u32, components: Option<Compound>) -> El {
        match components.filter(|c| !c.is_empty()) {
            Some(components) => El::Stack {
                id: id.to_owned(),
                count,
                small: false,
                components,
            },
            None => Self::item(id, count),
        }
    }
    /// An item's small icon with optional component patch.
    pub fn small_with(id: &str, components: Option<Compound>) -> El {
        match components.filter(|c| !c.is_empty()) {
            Some(components) => El::Stack {
                id: id.to_owned(),
                count: 1,
                small: true,
                components,
            },
            None => Self::small(id),
        }
    }
    /// Box icon directive with optional component patch.
    pub fn icon_with(id: &str, components: Option<Compound>) -> El {
        match components.filter(|c| !c.is_empty()) {
            Some(components) => El::StackIcon {
                id: id.to_owned(),
                components,
            },
            None => El::Icon(id.to_owned()),
        }
    }
}

pub(crate) fn encode_components(patch: &Compound) -> Option<String> {
    if patch.is_empty() {
        return None;
    }
    let mut w = mod_api::wire::Writer::default();
    w.limit(4096);
    w.put(patch);
    if w.error().is_some() {
        return None;
    }
    let bytes = w.into_bytes();
    let mut hex = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Some(hex)
}

pub(crate) fn decode_components(hex: &str) -> Option<Compound> {
    if hex.is_empty() || !hex.len().is_multiple_of(2) || hex.len() > 8192 {
        return None;
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().as_chunks::<2>().0 {
        let s = std::str::from_utf8(pair).ok()?;
        bytes.push(u8::from_str_radix(s, 16).ok()?);
    }
    mod_api::wire::Reader::decode::<Compound>(&bytes).ok()
}

pub(crate) fn stack_components(stack: &ItemStack) -> Option<Compound> {
    let mut patch = stack
        .components()
        .map(|c| c.as_nbt().clone())
        .unwrap_or_default();
    if let Some(damage) = stack.damage_component() {
        patch.insert(
            JavaString::from("minecraft:damage"),
            Tag::Int(damage as i32),
        );
    }
    (!patch.is_empty()).then_some(patch)
}

const SEP: char = '\u{1f}';
const CMD: char = '\u{1}';

/// A line as text: elements apart by `\u{1f}`, each but text starting `\u{1}`. What crosses the network.
pub fn encode(line: &Line) -> String {
    let clean = |t: &str| t.replace([CMD, SEP, '\n'], " ");
    let parts: Vec<String> = line
        .els
        .iter()
        .map(|e| match e {
            El::Text(t) => clean(t),
            El::Small(t) => format!("{CMD}m {}", clean(t)),
            El::Mark(t) => format!("{CMD}k {}", clean(t)),
            El::Icon(id) => format!("{CMD}I {id}"),
            El::StackIcon { id, components } => match encode_components(components) {
                Some(hex) => format!("{CMD}J {id} {hex}"),
                None => format!("{CMD}I {id}"),
            },
            El::Badge => format!("{CMD}W"),
            El::Title(t) => format!("{CMD}T {}", clean(t)),
            El::Stats { absorb, armor } => format!("{CMD}S {absorb} {armor}"),
            El::SpecialId(t) => format!("{CMD}R {}", clean(t)),
            El::Item { id, count, small } => format!("{CMD}i {id} {count} {}", u8::from(*small)),
            El::Stack {
                id,
                count,
                small,
                components,
            } => match encode_components(components) {
                Some(hex) => format!("{CMD}j {id} {count} {} {hex}", u8::from(*small)),
                None => format!("{CMD}i {id} {count} {}", u8::from(*small)),
            },
            El::ItemText {
                id,
                text,
                components,
            } => {
                let hex = components
                    .as_ref()
                    .and_then(encode_components)
                    .unwrap_or_else(|| "-".to_owned());
                format!("{CMD}t {id} {hex} {}", clean(text))
            }
            El::Priority(p) => format!("{CMD}P {p}"),
            El::Arrow(f) => format!("{CMD}a {f}"),
            El::Bar { frac, color, text } => format!("{CMD}b {frac} {color} {}", clean(text)),
            El::Fluid(f) => format!("{CMD}f {}", clean(f)),
            El::FluidBar { fluid, frac, text } => {
                format!("{CMD}F {frac} {} {}", clean(fluid), clean(text))
            }
            El::Hearts {
                health,
                max,
                absorb,
            } => format!("{CMD}h {health} {max} {absorb}"),
            El::Armor(a) => format!("{CMD}r {a}"),
            El::Space(w) => format!("{CMD}s {w}"),
            El::Energy => format!("{CMD}e"),
        })
        .collect();
    parts.join(&SEP.to_string())
}

/// `encode`'s inverse. Unknown elements are left out, so a newer server's lines still read.
pub fn decode(s: &str) -> Line {
    let mut line = Line::new();
    for part in s.split(SEP) {
        let Some(cmd) = part.strip_prefix(CMD) else {
            if !part.is_empty() {
                line.els.push(El::Text(part.to_owned()));
            }
            continue;
        };
        let w: Vec<&str> = cmd.splitn(4, ' ').collect();
        let f = |i: usize| {
            w.get(i)
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
        };
        let rest = || cmd.get(2..).unwrap_or("").to_owned();
        match w.first().copied() {
            Some("i") => line.els.push(El::Item {
                id: w.get(1).copied().unwrap_or("minecraft:air").to_owned(),
                count: f(2).max(0.0) as u32,
                small: w.get(3) == Some(&"1"),
            }),
            Some("j") => {
                let p: Vec<&str> = cmd.splitn(5, ' ').collect();
                let id = p.get(1).copied().unwrap_or("minecraft:air").to_owned();
                let count = p.get(2).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                let small = p.get(3) == Some(&"1");
                match p.get(4).and_then(|hex| decode_components(hex)) {
                    Some(components) => line.els.push(El::Stack {
                        id,
                        count,
                        small,
                        components,
                    }),
                    None => line.els.push(El::Item { id, count, small }),
                }
            }
            Some("t") => {
                let p: Vec<&str> = cmd.splitn(4, ' ').collect();
                line.els.push(El::ItemText {
                    id: p.get(1).copied().unwrap_or("minecraft:air").to_owned(),
                    components: p
                        .get(2)
                        .filter(|h| **h != "-")
                        .and_then(|hex| decode_components(hex)),
                    text: p.get(3).copied().unwrap_or("").to_owned(),
                });
            }
            Some("P") => {
                if let Some(p) = w.get(1).and_then(|v| v.parse::<i32>().ok()) {
                    line.els.push(El::Priority(p));
                }
            }
            Some("a") => line.els.push(El::Arrow(f(1))),
            Some("b") => line.els.push(El::Bar {
                frac: f(1),
                color: f(2) as u32,
                text: w.get(3).copied().unwrap_or("").to_owned(),
            }),
            Some("f") => line.els.push(El::Fluid(rest())),
            Some("F") => line.els.push(El::FluidBar {
                fluid: w.get(2).copied().unwrap_or("").to_owned(),
                frac: f(1),
                text: w.get(3).copied().unwrap_or("").to_owned(),
            }),
            Some("h") => line.els.push(El::Hearts {
                health: f(1),
                max: f(2),
                absorb: f(3),
            }),
            Some("r") => line.els.push(El::Armor(f(1))),
            Some("s") => line.els.push(El::Space(f(1).clamp(0.0, 200.0))),
            Some("e") => line.els.push(El::Energy),
            Some("m") => line.els.push(El::Small(rest())),
            Some("k") => line.els.push(El::Mark(rest())),
            Some("I") => line.els.push(El::Icon(
                w.get(1).copied().unwrap_or("minecraft:air").to_owned(),
            )),
            Some("J") => {
                let id = w.get(1).copied().unwrap_or("minecraft:air").to_owned();
                match w.get(2).and_then(|hex| decode_components(hex)) {
                    Some(components) => line.els.push(El::StackIcon { id, components }),
                    None => line.els.push(El::Icon(id)),
                }
            }
            Some("W") => line.els.push(El::Badge),
            Some("T") => line.els.push(El::Title(rest())),
            Some("S") => line.els.push(El::Stats {
                absorb: f(1),
                armor: f(2),
            }),
            Some("R") => line.els.push(El::SpecialId(rest())),
            _ => {}
        }
    }
    line
}

pub(crate) const TR_OPEN: char = '\u{2}';
pub(crate) const TR_SEP: char = '\u{3}';
pub(crate) const TR_CLOSE: char = '\u{4}';

/// `Component.translatable(key, args)` as text: a marker the client replaces with the pattern of `key` in its own
/// language (`fallback` when it has none), `%s`, `%d`, `%1$s` and `{0}` filled with `args`. Args may hold markers too.
/// What a server provider writes where a Java one would write a translatable component.
pub fn tr(key: &str, fallback: &str, args: &[&str]) -> String {
    let clean = |t: &str| t.replace([TR_SEP, '\n'], " ");
    let mut out = String::new();
    out.push(TR_OPEN);
    out.push_str(&clean(key));
    out.push(TR_SEP);
    out.push_str(&clean(fallback));
    for a in args {
        out.push(TR_SEP);
        out.push_str(&clean_arg(a));
    }
    out.push(TR_CLOSE);
    out
}

/// An argument as a marker carries it: a separator outside a nested marker can't stand, one inside belongs to it.
fn clean_arg(a: &str) -> String {
    let mut depth = 0u32;
    a.chars()
        .map(|c| match c {
            TR_OPEN => {
                depth += 1;
                c
            }
            TR_CLOSE => {
                depth = depth.saturating_sub(1);
                c
            }
            TR_SEP if depth == 0 => ' ',
            '\n' => ' ',
            _ => c,
        })
        .collect()
}

/// An item's name (its hover name, `item.<ns>.<path>` or `block.<ns>.<path>`) as a marker the client resolves.
pub fn item_name(id: &str) -> String {
    tr("@item", id, &[id])
}

/// An entity type's name (`entity.<ns>.<path>`) as a marker the client resolves.
pub fn entity_name(id: &str) -> String {
    tr("@entity", id, &[id])
}

/// A fluid's name (`ClientHost::fluid_name`) as a marker the client resolves.
pub fn fluid_name(id: &str) -> String {
    tr("@fluid", id, &[id])
}

/// What the player looks at.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A block (or a fluid): its position, its id (`minecraft:chest`; what it passes for under Jade's built-in
    /// camouflage), its state as `minecraft:chest[facing=north,...]`, and where the crosshair meets it.
    Block {
        pos: [i32; 3],
        block: String,
        state: String,
        hit: [f64; 3],
    },
    /// An entity: its network id and type (`minecraft:zombie`), once the server has said what it is.
    Entity { id: u32, kind: String },
}

/// A request the server answers: what the asking player looks at, and how.
#[derive(Clone, Debug)]
pub struct Request {
    /// The asking player.
    pub player: u128,
    /// Their dimension (`minecraft:overworld`).
    pub dimension: String,
    /// The block (for an entity request, the block the entity stands in).
    pub pos: [i32; 3],
    /// The block's id, as the server sees it.
    pub block: String,
    /// The entity, for an entity request.
    pub entity: Option<u32>,
    /// Show Details is held.
    pub details: bool,
    /// Where the crosshair meets the block, as the client said (the server checked it is near the block).
    pub hit: Option<[f64; 3]>,
}

/// A plugin's lines on the client (IBlockComponentProvider / IEntityComponentProvider.appendTooltip).
pub type ClientProvider = fn(&dyn ClientHost, &Target, &mut Vec<Line>);
/// A plugin's lines from the server's state for a block (IServerDataProvider<BlockAccessor> with its client half).
pub type ServerProvider = fn(&mut dyn ServerHost, &Request, &mut Vec<Line>);
/// The same for an entity (IServerDataProvider<EntityAccessor>).
pub type ServerEntityProvider = fn(&mut dyn ServerHost, &Request, EntityRef, &mut Vec<Line>);
/// IServerExtensionProvider<ProgressView.Data>: a machine's progress bars, how far along (0 to 1) and the text above
/// the bar.
pub type ProgressProvider = fn(&mut dyn ServerHost, &Request) -> Vec<(f32, Option<String>)>;
/// A plugin's name for a block target (IComponentProvider.getIcon and the title it replaces): its icon's item, title
/// and mod namespace. The first provider to answer wins.
pub type NameProvider = fn(&dyn ClientHost, &Target) -> Option<(String, String, String)>;
/// A recipe viewer's lookup (JEICompat): show the recipes (`uses` false) or the uses of an item. True when shown.
pub type RecipeLookup = fn(&mut dyn ClientHost, &str, bool) -> bool;

/// A registered provider: its function, priority (IJadeProvider.getDefaultPriority) and uid (IJadeProvider.getUid),
/// the key `config/jade/sort-order.json` overrides its priority by.
#[derive(Clone, Copy)]
pub(crate) struct Prov<F> {
    pub f: F,
    pub priority: i32,
    pub uid: Option<&'static str>,
}

pub(crate) struct Registry {
    pub client: Vec<Prov<ClientProvider>>,
    pub server: Vec<Prov<ServerProvider>>,
    pub server_entity: Vec<Prov<ServerEntityProvider>>,
    pub progress: Vec<ProgressProvider>,
    pub names: Vec<NameProvider>,
    /// key, label, default.
    pub options: Vec<(&'static str, &'static str, bool)>,
    /// The options that aren't on/off (`register_option_cycle`, `_slider`, `_text`).
    pub typed: Vec<TypedOption>,
    /// Namespace or block id: items, energy, fluids left out.
    pub hidden: Vec<(&'static str, [bool; 3])>,
    pub mod_names: Vec<(&'static str, &'static str)>,
    pub lookup: Option<RecipeLookup>,
    pub callbacks: Callbacks,
    /// The harvest tool registry (ToolTypeRegistry): empty until first read, then Jade's own types first.
    pub tool_types: Vec<ToolType>,
    pub tools_generation: u32,
}

pub(crate) static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    client: Vec::new(),
    server: Vec::new(),
    server_entity: Vec::new(),
    progress: Vec::new(),
    names: Vec::new(),
    options: Vec::new(),
    typed: Vec::new(),
    hidden: Vec::new(),
    mod_names: Vec::new(),
    lookup: None,
    callbacks: Callbacks {
        before_collect: Vec::new(),
        collected: Vec::new(),
        ray_trace: Vec::new(),
        before_render: Vec::new(),
        after_render: Vec::new(),
        item_mod_name: Vec::new(),
    },
    tool_types: Vec::new(),
    tools_generation: 0,
});

pub(crate) fn registry<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    let mut guard = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard)
}

fn add<T: Copy>(list: &mut Vec<T>, f: T, same: impl Fn(&T, &T) -> bool) {
    if !list.iter().any(|g| same(g, &f)) {
        list.push(f);
    }
}

fn add_prov<F: Copy>(list: &mut Vec<Prov<F>>, f: F, priority: i32, uid: Option<&'static str>, addr: fn(&F) -> usize) {
    if let Some(p) = list.iter_mut().find(|p| addr(&p.f) == addr(&f)) {
        // Registering again with a priority or uid updates them (the default registration leaves them).
        if uid.is_some() {
            p.priority = priority;
            p.uid = uid;
        }
        return;
    }
    list.push(Prov { f, priority, uid });
}

/// Adds a client provider (once; calling again does nothing) at TooltipPosition.BODY (priority 0).
pub fn register_client(f: ClientProvider) {
    registry(|r| add_prov(&mut r.client, f, 0, None, |f| *f as usize));
}

/// Adds a server provider for blocks (once) at priority 0.
pub fn register_server(f: ServerProvider) {
    registry(|r| add_prov(&mut r.server, f, 0, None, |f| *f as usize));
}

/// Adds a server provider for entities (once) at priority 0.
pub fn register_server_entity(f: ServerEntityProvider) {
    registry(|r| add_prov(&mut r.server_entity, f, 0, None, |f| *f as usize));
}

/// TooltipPosition: where a provider's lines go. Lower comes first; Jade's own providers use the same scale
/// (object name -10100, registry name -9900, health -8000, distance -4600, block states -4500, enchanting power
/// -400, most lines 0, item/fluid/energy storage and progress 1000, harvest tool 8000, mod name 9999).
pub mod position {
    pub const HEAD: i32 = -10000;
    pub const BODY: i32 = 0;
    pub const TAIL: i32 = 10000;
}

/// `registerBlockComponent`/`registerEntityComponent` with the provider's uid and getDefaultPriority: a client
/// provider whose lines are placed by `priority` among Jade's own and other mods' lines (equal priorities keep the
/// order of registration, Jade's providers first). The uid (`ae2:grid_node_state`) is the key a player can override
/// the priority with in `config/jade/sort-order.json`, as in Jade. Registering the same function again updates them.
pub fn register_client_at(uid: &'static str, priority: i32, f: ClientProvider) {
    registry(|r| add_prov(&mut r.client, f, priority, Some(uid), |f| *f as usize));
}

/// [`register_client_at`] for a server provider for blocks (IServerDataProvider<BlockAccessor> with its client
/// half's priority): its lines carry the priority to the client.
pub fn register_server_at(uid: &'static str, priority: i32, f: ServerProvider) {
    registry(|r| add_prov(&mut r.server, f, priority, Some(uid), |f| *f as usize));
}

/// [`register_client_at`] for a server provider for entities.
pub fn register_server_entity_at(uid: &'static str, priority: i32, f: ServerEntityProvider) {
    registry(|r| add_prov(&mut r.server_entity, f, priority, Some(uid), |f| *f as usize));
}

/// Marks the lines `lines[from..]` as written by a provider of `priority` (Jade's own providers' lines, and other
/// mods' through the registry).
pub(crate) fn tag_lines(lines: &mut [Line], from: usize, priority: i32) {
    if priority == 0 {
        return;
    }
    for l in lines.iter_mut().skip(from) {
        if !l.els.iter().any(|e| matches!(e, El::Priority(_))) {
            l.els.insert(0, El::Priority(priority));
        }
    }
}

/// A line's priority (0 when it has none).
pub(crate) fn line_priority(l: &Line) -> i32 {
    l.els
        .iter()
        .find_map(|e| match e {
            El::Priority(p) => Some(*p),
            _ => None,
        })
        .unwrap_or(0)
}

/// Orders lines by priority, keeping the order of equal ones (Jade's PriorityStore sort), and drops the markers.
pub(crate) fn sort_lines(lines: &mut Vec<Line>) {
    if lines.iter().any(|l| line_priority(l) != 0) {
        lines.sort_by_key(line_priority);
    }
    for l in lines.iter_mut() {
        l.els.retain(|e| !matches!(e, El::Priority(_)));
    }
}

/// A provider's priority as `config/jade/sort-order.json` may override it (PriorityStore.configurable).
pub(crate) fn priority_of(host: &dyn Host, uid: Option<&str>, default: i32) -> i32 {
    match uid {
        Some(uid) => crate::opts::sort_order(host, uid).unwrap_or(default),
        None => default,
    }
}

// ---- Callbacks (IWailaClientRegistration.add...Callback), each with a priority, lowest first ----

/// JadeBeforeTooltipCollectCallback: before Jade collects the box's lines; true stops it (no box this frame).
pub type BeforeTooltipCollect = fn(&dyn ClientHost, &Target) -> bool;
/// JadeTooltipCollectedCallback: the box's lines once collected and ordered, to change, add or remove.
pub type TooltipCollected = fn(&dyn ClientHost, &Target, &mut Vec<Line>);
/// JadeRayTraceCallback: what the box shows, given what the ray found (`current`, after earlier callbacks) and what
/// it found first (`original`). Return what to show; None shows nothing.
pub type RayTrace = fn(&dyn ClientHost, Option<Target>, Option<&Target>) -> Option<Target>;
/// JadeBeforeRenderCallback: before the box is drawn at `rect` (GUI x, y, width, height); true skips drawing it.
pub type BeforeRender = fn(&dyn ClientHost, &Target, [f32; 4], &mut dyn DrawContext) -> bool;
/// JadeAfterRenderCallback: after the box is drawn at `rect`, to draw over it.
pub type AfterRender = fn(&dyn ClientHost, &Target, [f32; 4], &mut dyn DrawContext);
/// JadeItemModNameCallback: the mod name for an item (the item tooltip's mod name line and Jade's mod name), or None
/// to leave it to the next callback and then to the item's namespace.
pub type ItemModName = fn(&dyn ClientHost, &str) -> Option<String>;

pub(crate) struct Callbacks {
    pub before_collect: Vec<(i32, BeforeTooltipCollect)>,
    pub collected: Vec<(i32, TooltipCollected)>,
    pub ray_trace: Vec<(i32, RayTrace)>,
    pub before_render: Vec<(i32, BeforeRender)>,
    pub after_render: Vec<(i32, AfterRender)>,
    pub item_mod_name: Vec<(i32, ItemModName)>,
}

fn add_cb<F: Copy>(list: &mut Vec<(i32, F)>, priority: i32, f: F, addr: fn(&F) -> usize) {
    if list.iter().any(|(_, g)| addr(g) == addr(&f)) {
        return;
    }
    // CallbackContainer: sorted by priority; equal ones in the order they came.
    let at = list.partition_point(|(p, _)| *p <= priority);
    list.insert(at, (priority, f));
}

/// addBeforeTooltipCollectCallback(priority, callback).
pub fn add_before_tooltip_collect_callback(priority: i32, f: BeforeTooltipCollect) {
    registry(|r| add_cb(&mut r.callbacks.before_collect, priority, f, |f| *f as usize));
}
/// addTooltipCollectedCallback(priority, callback).
pub fn add_tooltip_collected_callback(priority: i32, f: TooltipCollected) {
    registry(|r| add_cb(&mut r.callbacks.collected, priority, f, |f| *f as usize));
}
/// addRayTraceCallback(priority, callback).
pub fn add_ray_trace_callback(priority: i32, f: RayTrace) {
    registry(|r| add_cb(&mut r.callbacks.ray_trace, priority, f, |f| *f as usize));
}
/// addBeforeRenderCallback(priority, callback).
pub fn add_before_render_callback(priority: i32, f: BeforeRender) {
    registry(|r| add_cb(&mut r.callbacks.before_render, priority, f, |f| *f as usize));
}
/// addAfterRenderCallback(priority, callback).
pub fn add_after_render_callback(priority: i32, f: AfterRender) {
    registry(|r| add_cb(&mut r.callbacks.after_render, priority, f, |f| *f as usize));
}
/// addItemModNameCallback(priority, callback).
pub fn add_item_mod_name_callback(priority: i32, f: ItemModName) {
    registry(|r| add_cb(&mut r.callbacks.item_mod_name, priority, f, |f| *f as usize));
}

pub(crate) fn callbacks<R>(f: impl FnOnce(&Callbacks) -> R) -> R {
    registry(|r| f(&r.callbacks))
}

/// The mod name the item mod name callbacks give an item, if any (WailaClientRegistration's itemModNameCallback).
pub(crate) fn item_mod_name(h: &dyn ClientHost, item: &str) -> Option<String> {
    let cbs: Vec<ItemModName> = callbacks(|c| c.item_mod_name.iter().map(|(_, f)| *f).collect());
    cbs.into_iter().find_map(|f| f(h, item))
}

// ---- Harvest tool registry (IWailaClientRegistration.addHarvestPlugin, ToolTypeRegistry) ----

/// A tier's test of a block (ToolTier's predicate): whether this tier's tool is right for it.
pub type TierTest = fn(&dyn ClientHost, &str) -> bool;

/// ToolTier: a tool of one tier, the item its icon shows, and how it is tested. Without a test it is
/// `ToolTier.item`: the game's `isCorrectToolForDrops` for a default stack of the item. `extra_blocks` are blocks it
/// also suits (addExtraBlocks).
#[derive(Clone, Debug)]
pub struct ToolTier {
    pub uid: String,
    pub item: String,
    pub test: Option<TierTest>,
    pub always_fail: bool,
    pub extra_blocks: Vec<String>,
}

impl ToolTier {
    /// ToolTier.item(item): the item's own rule, uid the item id.
    pub fn item(item: &str) -> Self {
        Self { uid: item.to_owned(), item: item.to_owned(), test: None, always_fail: false, extra_blocks: Vec::new() }
    }
    /// ToolTier.of(uid, tool, predicate).
    pub fn of(uid: &str, item: &str, test: TierTest) -> Self {
        Self { uid: uid.to_owned(), item: item.to_owned(), test: Some(test), always_fail: false, extra_blocks: Vec::new() }
    }
    /// ToolTier.alwaysFail(item): shown in lists, never right.
    pub fn always_fail(item: &str) -> Self {
        Self { uid: item.to_owned(), item: item.to_owned(), test: None, always_fail: true, extra_blocks: Vec::new() }
    }
}

/// ToolType: tiers lowest first; `skip_insta` leaves out blocks that break at once and need no tool
/// (SimpleToolType.skipInstaBreakingBlock).
#[derive(Clone, Debug)]
pub struct ToolType {
    pub uid: String,
    pub skip_insta: bool,
    pub tiers: Vec<ToolTier>,
}

fn vanilla_tools() -> Vec<ToolType> {
    let tiers = |kind: &str| -> Vec<ToolTier> {
        ["wooden", "golden", "stone", "copper", "iron", "diamond", "netherite"]
            .iter()
            .map(|m| ToolTier::item(&format!("minecraft:{m}_{kind}")))
            .collect()
    };
    let mut v: Vec<ToolType> = ["pickaxe", "axe", "shovel", "hoe"]
        .iter()
        .map(|k| ToolType { uid: format!("jade:{k}"), skip_insta: true, tiers: tiers(k) })
        .collect();
    v.push(ToolType { uid: "jade:sword".into(), skip_insta: true, tiers: vec![ToolTier::item("minecraft:wooden_sword")] });
    v.push(ToolType { uid: "jade:shears".into(), skip_insta: false, tiers: vec![ToolTier::item("minecraft:shears")] });
    v
}

/// Runs `f` on the tool types, Jade's own registered first.
pub(crate) fn with_tools<R>(f: impl FnOnce(&mut Vec<ToolType>, &mut u32) -> R) -> R {
    registry(|r| {
        if r.tool_types.is_empty() {
            r.tool_types = vanilla_tools();
        }
        f(&mut r.tool_types, &mut r.tools_generation)
    })
}

/// The harvest tool types as they are now (ToolTypeRegistry), and a number that changes with each edit.
pub(crate) fn tool_types() -> (Vec<ToolType>, u32) {
    with_tools(|t, g| (t.clone(), *g))
}

/// ToolTypeRegistry.type(uid, skipInstaBreakingBlock): the type, added (with no tiers) if new.
pub fn tool_type(uid: &str, skip_insta: bool) {
    with_tools(|t, g| {
        if !t.iter().any(|x| x.uid == uid) {
            t.push(ToolType { uid: uid.to_owned(), skip_insta, tiers: Vec::new() });
            *g += 1;
        }
    });
}

/// ToolType.addTier: a tier after the type's others (the type is added if new).
pub fn add_tool_tier(type_uid: &str, tier: ToolTier) {
    tool_type(type_uid, true);
    with_tools(|t, g| {
        if let Some(ty) = t.iter_mut().find(|x| x.uid == type_uid)
            && !ty.tiers.iter().any(|x| x.uid == tier.uid)
        {
            ty.tiers.push(tier);
            *g += 1;
        }
    });
}

/// ToolTypeRegistry.insertTierBefore / insertTierAfter: `tier` next to `target` in `type_uid` (after the others
/// when `target` isn't there). True when inserted next to `target`.
pub fn insert_tool_tier(type_uid: &str, target: &str, tier: ToolTier, after: bool) -> bool {
    tool_type(type_uid, true);
    with_tools(|t, g| {
        let Some(ty) = t.iter_mut().find(|x| x.uid == type_uid) else { return false };
        if ty.tiers.iter().any(|x| x.uid == tier.uid) {
            return false;
        }
        *g += 1;
        match ty.tiers.iter().position(|x| x.uid == target) {
            Some(i) => {
                ty.tiers.insert(if after { i + 1 } else { i }, tier);
                true
            }
            None => {
                ty.tiers.push(tier);
                false
            }
        }
    })
}

/// ToolType.removeTier.
pub fn remove_tool_tier(type_uid: &str, tier_uid: &str) {
    with_tools(|t, g| {
        if let Some(ty) = t.iter_mut().find(|x| x.uid == type_uid) {
            let n = ty.tiers.len();
            ty.tiers.retain(|x| x.uid != tier_uid);
            if ty.tiers.len() != n {
                *g += 1;
            }
        }
    });
}

/// ToolTier.addExtraBlocks: blocks a tier also suits.
pub fn add_tier_extra_blocks(type_uid: &str, tier_uid: &str, blocks: &[&str]) {
    with_tools(|t, g| {
        if let Some(tier) = t
            .iter_mut()
            .find(|x| x.uid == type_uid)
            .and_then(|ty| ty.tiers.iter_mut().find(|x| x.uid == tier_uid))
        {
            for b in blocks {
                if !tier.extra_blocks.iter().any(|x| x == b) {
                    tier.extra_blocks.push((*b).to_owned());
                }
            }
            *g += 1;
        }
    });
}

/// `registerProgress`: adds a progress provider (once). A mod block with no provider still gets a bar from the ints
/// `progress` and `max_progress` its block entity saves.
pub fn register_progress(f: ProgressProvider) {
    registry(|r| add(&mut r.progress, f, |a, b| *a as usize == *b as usize));
}

/// Adds a name provider (once).
pub fn register_name(f: NameProvider) {
    registry(|r| add(&mut r.names, f, |a, b| *a as usize == *b as usize));
}

/// IWailaClientRegistration.addConfig: an on/off option in Plugin Settings under the mod's name, kept with Jade's
/// settings under `key` (once). Pick a key no other mod does: `plugin_<modid>.<name>` (`plugin_ae2.power_storage`).
/// The server reads it for the player who asked ([`plugin_on`]).
pub fn register_option(key: &'static str, label: &'static str, default_on: bool) {
    let added = registry(|r| {
        let new = !r.options.iter().any(|(k, _, _)| *k == key);
        if new {
            r.options.push((key, label, default_on));
        }
        new
    });
    if added {
        crate::opts::settings_changed();
    }
}

/// A plugin's option. In a server provider this answers for the player who asked (their request names the toggles
/// they have off); elsewhere it is this game's own setting.
pub fn plugin_on(host: &dyn Host, key: &str) -> bool {
    crate::opts::on(host, key)
}

/// What a plugin's option that isn't on/off takes (IWailaClientRegistration.addConfig's other overloads).
#[derive(Clone, Copy)]
pub(crate) enum OptionKind {
    /// One of the values (value, label): an enum's CycleButton.
    Cycle(&'static [(&'static str, &'static str)]),
    /// A number from `min` to `max` in steps of `step` (whole numbers when the step is): a slider.
    Slider { min: f64, max: f64, step: f64 },
    /// A text the validator passes: an input box, red while it doesn't.
    Text(fn(&str) -> bool),
}

/// A plugin's option that isn't on/off.
#[derive(Clone)]
pub(crate) struct TypedOption {
    pub key: &'static str,
    pub label: &'static str,
    pub default: String,
    pub kind: OptionKind,
}

impl TypedOption {
    /// Whether `value` is one this option can hold (a text up to 256 bytes).
    pub fn accepts(&self, value: &str) -> bool {
        match self.kind {
            OptionKind::Cycle(values) => values.iter().any(|(v, _)| *v == value),
            OptionKind::Slider { min, max, .. } => value
                .parse::<f64>()
                .is_ok_and(|v| v.is_finite() && v >= min && v <= max),
            OptionKind::Text(valid) => value.len() <= 256 && valid(value),
        }
    }
}

/// The typed option `key`, if a plugin added one.
pub(crate) fn typed_option(key: &str) -> Option<TypedOption> {
    registry(|r| r.typed.iter().find(|t| t.key == key).cloned())
}

fn add_typed(option: TypedOption) {
    let added = registry(|r| {
        let new = !r.options.iter().any(|(k, _, _)| *k == option.key)
            && !r.typed.iter().any(|t| t.key == option.key);
        if new {
            r.typed.push(option);
        }
        new
    });
    if added {
        crate::opts::settings_changed();
    }
}

/// A slider's value as kept: a whole number when the step is one, else up to two places.
pub(crate) fn slider_text(value: f64, step: f64) -> String {
    if step >= 1.0 && step.fract() == 0.0 {
        format!("{}", value.round() as i64)
    } else {
        crate::opts::trim2(value)
    }
}

/// IWailaClientRegistration.addConfig with an enum: an option in Plugin Settings that steps through `values`
/// (`(value, label)`, the value kept), starting at `default` (once). Keys as [`register_option`]; read it with
/// [`plugin_value`].
pub fn register_option_cycle(
    key: &'static str,
    label: &'static str,
    default: &'static str,
    values: &'static [(&'static str, &'static str)],
) {
    add_typed(TypedOption {
        key,
        label,
        default: default.to_owned(),
        kind: OptionKind::Cycle(values),
    });
}

/// IWailaClientRegistration.addConfig with an int or float and a slider: a number from `min` to `max`, moved in steps
/// of `step` (a step of 1 keeps whole numbers), starting at `default` (once). Read it with [`plugin_num`].
pub fn register_option_slider(
    key: &'static str,
    label: &'static str,
    default: f64,
    min: f64,
    max: f64,
    step: f64,
) {
    let (min, max) = if min <= max { (min, max) } else { (max, min) };
    add_typed(TypedOption {
        key,
        label,
        default: slider_text(default.clamp(min, max), step),
        kind: OptionKind::Slider {
            min,
            max,
            step: if step > 0.0 { step } else { 0.01 },
        },
    });
}

/// IWailaClientRegistration.addConfig with a String and a validator: an input box, starting at `default` (once).
/// Save & Quit refuses while the text doesn't pass `valid`; a text of more than 256 bytes isn't kept. Read it with
/// [`plugin_value`].
pub fn register_option_text(
    key: &'static str,
    label: &'static str,
    default: &'static str,
    valid: fn(&str) -> bool,
) {
    add_typed(TypedOption {
        key,
        label,
        default: default.to_owned(),
        kind: OptionKind::Text(valid),
    });
}

/// A plugin option's value as kept (a cycle's value, a slider's number, the text). In a server provider it is the
/// asking player's, as [`plugin_on`].
pub fn plugin_value(host: &dyn Host, key: &str) -> String {
    crate::opts::opt(host, key)
}

/// A plugin option's number: a slider's value, in its range; its default when what is kept isn't a number.
pub fn plugin_num(host: &dyn Host, key: &str) -> f64 {
    let typed = typed_option(key);
    let value = crate::opts::opt(host, key).parse::<f64>().ok().filter(|v| v.is_finite());
    match (value, typed) {
        (Some(v), Some(TypedOption { kind: OptionKind::Slider { min, max, .. }, .. })) => v.clamp(min, max),
        (Some(v), _) => v,
        (None, Some(t)) => t.default.parse().unwrap_or(0.0),
        (None, None) => 0.0,
    }
}

/// While a server provider answers a block request: where the player's crosshair meets the block.
pub fn request_hit() -> Option<[f64; 3]> {
    crate::server::request_hit()
}

/// BodyProviderAdapter / the `hide` of Jade's universal providers: blocks whose id starts with `prefix` (a namespace
/// `ae2:` or one block id) show no ItemStorageProvider, EnergyStorageProvider or FluidStorageProvider lines for the
/// kinds marked true, for a mod that draws them itself.
pub fn hide_storage(prefix: &'static str, items: bool, energy: bool, fluids: bool) {
    registry(|r| {
        if !r.hidden.iter().any(|(p, _)| *p == prefix) {
            r.hidden.push((prefix, [items, energy, fluids]));
        }
    });
}

/// The name Jade shows under the box for a mod's namespace (ModIdentification), when the language has no
/// `jade.modName.<namespace>`: `register_mod_name("ironfurnaces", "Iron Furnaces")`.
pub fn register_mod_name(namespace: &'static str, name: &'static str) {
    registry(|r| {
        if !r.mod_names.iter().any(|(n, _)| *n == namespace) {
            r.mod_names.push((namespace, name));
        }
    });
}

/// A recipe viewer's lookup, for Jade's Show Recipes and Show Uses keys (JEICompat). The last one set wins.
pub fn set_recipe_lookup(f: RecipeLookup) {
    registry(|r| r.lookup = Some(f));
}

pub(crate) fn hidden_storage(block: &str) -> [bool; 3] {
    registry(|r| {
        let mut out = [false; 3];
        for (prefix, kinds) in &r.hidden {
            if block.starts_with(prefix) {
                for i in 0..3 {
                    out[i] |= kinds[i];
                }
            }
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_text_and_priority_cross_the_wire() {
        let line = Line::new()
            .with(El::Priority(1000))
            .with(El::ItemText {
                id: "minecraft:beef".into(),
                text: tr("jade.seconds", "{0}s", &["12"]),
                components: None,
            });
        let d = decode(&encode(&line));
        assert_eq!(d.els.len(), 2);
        assert_eq!(d.els[0], El::Priority(1000));
        assert!(matches!(&d.els[1], El::ItemText { id, components: None, .. } if id == "minecraft:beef"));
        assert_eq!(line_priority(&d), 1000);
    }

    #[test]
    fn lines_sort_by_priority_keeping_ties_in_order() {
        let mut lines = vec![
            Line::text("title").with(El::Priority(-10100)),
            Line::text("body a"),
            Line::text("storage").with(El::Priority(1000)),
            Line::text("mod body"),
            Line::text("head").with(El::Priority(position::HEAD)),
            Line::text("mod").with(El::Priority(9999)),
        ];
        let mut tagged = vec![Line::text("x"), Line::text("y")];
        tag_lines(&mut tagged, 1, 500);
        assert_eq!(line_priority(&tagged[0]), 0);
        assert_eq!(line_priority(&tagged[1]), 500);
        sort_lines(&mut lines);
        let order: Vec<String> = lines
            .iter()
            .map(|l| match &l.els[0] {
                El::Text(t) => t.clone(),
                _ => String::new(),
            })
            .collect();
        assert_eq!(order, ["title", "head", "body a", "mod body", "storage", "mod"]);
        assert!(lines.iter().all(|l| l.els.iter().all(|e| !matches!(e, El::Priority(_)))));
    }

    #[test]
    fn callbacks_run_in_priority_order() {
        fn a(_: &dyn ClientHost, _: &str) -> Option<String> { None }
        fn b(_: &dyn ClientHost, _: &str) -> Option<String> { None }
        fn c(_: &dyn ClientHost, _: &str) -> Option<String> { None }
        let mut list: Vec<(i32, ItemModName)> = Vec::new();
        add_cb(&mut list, 5, a as ItemModName, |f| *f as usize);
        add_cb(&mut list, -1, b as ItemModName, |f| *f as usize);
        add_cb(&mut list, 5, c as ItemModName, |f| *f as usize);
        add_cb(&mut list, 0, a as ItemModName, |f| *f as usize);
        let p: Vec<i32> = list.iter().map(|(p, _)| *p).collect();
        assert_eq!(p, [-1, 5, 5]);
        assert_eq!(list[1].1 as usize, a as ItemModName as usize);
    }

    #[test]
    fn harvest_registry_starts_with_jades_types_and_takes_new_tiers() {
        let (types, g0) = tool_types();
        let uids: Vec<&str> = types.iter().map(|t| t.uid.as_str()).collect();
        assert_eq!(uids, ["jade:pickaxe", "jade:axe", "jade:shovel", "jade:hoe", "jade:sword", "jade:shears"]);
        assert_eq!(types[0].tiers[0].item, "minecraft:wooden_pickaxe");
        assert!(!types[5].skip_insta);
        assert!(insert_tool_tier("jade:pickaxe", "minecraft:iron_pickaxe", ToolTier::item("testmod:bronze_pickaxe"), false));
        add_tool_tier("testmod:hammer", ToolTier::item("testmod:stone_hammer"));
        add_tier_extra_blocks("testmod:hammer", "testmod:stone_hammer", &["minecraft:glass"]);
        let (types, g1) = tool_types();
        assert!(g1 > g0);
        let pick: Vec<&str> = types[0].tiers.iter().map(|t| t.item.as_str()).collect();
        assert_eq!(&pick[3..6], ["minecraft:copper_pickaxe", "testmod:bronze_pickaxe", "minecraft:iron_pickaxe"]);
        let hammer = types.iter().find(|t| t.uid == "testmod:hammer").unwrap();
        assert_eq!(hammer.tiers[0].extra_blocks, ["minecraft:glass"]);
        remove_tool_tier("jade:pickaxe", "testmod:bronze_pickaxe");
        assert_eq!(tool_types().0[0].tiers.len(), 7);
    }

    #[test]
    fn wire_round_trip_new_elements() {
        let mut comp = Compound::new();
        comp.insert(JavaString::from("minecraft:damage"), Tag::Int(7));
        let line = Line::new()
            .with(El::Stack {
                id: "minecraft:diamond_pickaxe".into(),
                count: 1,
                small: true,
                components: comp.clone(),
            })
            .with(El::StackIcon {
                id: "minecraft:player_head".into(),
                components: comp.clone(),
            })
            .with(El::Fluid("minecraft:water".into()))
            .with(El::FluidBar {
                fluid: "minecraft:lava".into(),
                frac: 0.5,
                text: "Lava 500mB".into(),
            })
            .with(El::SpecialId("Painting: minecraft:kebab".into()));
        let decoded = decode(&encode(&line));
        assert_eq!(decoded.els.len(), 5);
        assert!(
            matches!(&decoded.els[0], El::Stack { id, count: 1, small: true, components } if id == "minecraft:diamond_pickaxe" && components == &comp)
        );
        assert!(
            matches!(&decoded.els[1], El::StackIcon { id, components } if id == "minecraft:player_head" && components == &comp)
        );
        assert!(matches!(&decoded.els[2], El::Fluid(f) if f == "minecraft:water"));
        assert!(
            matches!(&decoded.els[3], El::FluidBar { fluid, frac, text } if fluid == "minecraft:lava" && (*frac - 0.5).abs() < 1e-6 && text == "Lava 500mB")
        );
        assert!(matches!(&decoded.els[4], El::SpecialId(s) if s == "Painting: minecraft:kebab"));
    }
}
