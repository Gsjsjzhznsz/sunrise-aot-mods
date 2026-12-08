//! The client: drawing the drawer fronts (TileEntityDrawersRenderer's fast item set, the quantify key's counts,
//! and DrawersRenderer's indicators, lock, claim, void, tape and shroud marks), framed drawers and trim in their
//! materials (DrawersCustomRenderer, TrimCustomRenderer), the left click on a front (MixinPlayerControllerMP),
//! the right click's client answer, and the drawer items' tooltips (ItemDrawers.addInformation).

use crate::data::*;
use crate::drawers::{orientation, slot_for_hit, turns};
use crate::util::*;
use mod_api::*;

const U: f32 = 1.0 / 16.0;

/// The pose with the origin at the block's centre, x to the viewer's right, y up and z out of the front.
fn face_pose(draw: &mut dyn BlockEntityDrawContext, facing: usize, rot: i32) {
    let c = [0.5, 0.5, 0.5];
    let (y, x) = turns(facing, rot);
    if y != 0 {
        draw.rotate_about([0.0, 1.0, 0.0], -90.0 * y as f32, c);
    }
    if x != 0 {
        draw.rotate_about([1.0, 0.0, 0.0], -90.0 * x as f32, c);
    }
    draw.rotate_about([0.0, 1.0, 0.0], 180.0, c);
    draw.translate([0.5, 0.5, 0.5]);
}

/// A front-local point (pixels from the left and from the bottom) in the face pose.
fn fp(u: f32, v: f32, z: f32) -> [f32; 3] {
    [u * U - 0.5, v * U - 0.5, z]
}

/// A quad of `sprite` over the front rectangle `u0..u1`, `v0..v1` (pixels, v from the bottom), UVs `uv`.
fn front_quad(draw: &mut dyn BlockEntityDrawContext, sprite: &str, r: [f32; 4], z: f32, uv: [f32; 4], tint: u32) {
    let [u0, v0, u1, v1] = r;
    draw.quad(sprite, [fp(u0, v1, z), fp(u0, v0, z), fp(u1, v0, z), fp(u1, v1, z)], uv, tint);
}

/// The same with UVs from the position (1.7.10's position-mapped faces).
fn front_quad_pos(draw: &mut dyn BlockEntityDrawContext, sprite: &str, r: [f32; 4], z: f32, tint: u32) {
    let [u0, v0, u1, v1] = r;
    front_quad(draw, sprite, r, z, [u0, 16.0 - v1, u1, 16.0 - v0], tint);
}

/// drawerXYWH: each slot's rectangle (x, y from the bottom, w, h).
fn slot_rects(kind: Kind) -> &'static [[f32; 4]] {
    match (kind, kind.drawer_count()) {
        (Kind::Compacting, _) => &[[0.0, 8.0, 16.0, 8.0], [0.0, 0.0, 8.0, 8.0], [8.0, 0.0, 8.0, 8.0]],
        (_, 1) => &[[0.0, 0.0, 16.0, 16.0]],
        (_, 2) => &[[0.0, 8.0, 16.0, 8.0], [0.0, 0.0, 16.0, 8.0]],
        _ => &[[0.0, 8.0, 8.0, 8.0], [0.0, 0.0, 8.0, 8.0], [8.0, 8.0, 8.0, 8.0], [8.0, 0.0, 8.0, 8.0]],
    }
}

/// The fast item set's offsets (itemOffset*X, *Y).
fn item_offset(n: usize, slot: usize) -> (f32, f32) {
    match n {
        1 => (0.5, 8.25),
        2 => ([0.5, 0.5][slot], [10.25, 2.25][slot]),
        3 => ([0.5, 0.25, 0.75][slot], [9.75, 2.25, 2.25][slot]),
        _ => ([0.25, 0.25, 0.75, 0.75][slot], [10.25, 2.25, 10.25, 2.25][slot]),
    }
}

/// drawDrawerTexts' text positions (centre x, top y from the top).
fn text_offset(n: usize, slot: usize) -> (f32, f32) {
    match (n, slot) {
        (2, 0) => (8.0, 6.0),
        (2, _) => (8.0, 14.0),
        (3, 0) => (8.0, 7.0),
        (3, 1) => (4.0, 14.0),
        (3, _) => (12.0, 14.0),
        (4, 0) => (4.0, 6.0),
        (4, 1) => (4.0, 14.0),
        (4, 2) => (12.0, 6.0),
        (4, _) => (12.0, 14.0),
        _ => (8.0, 14.0),
    }
}

/// CountFormatter.formatApprox.
pub(crate) fn format_count(count: i32) -> String {
    let c = count as f64;
    if count >= 1_000_000_000 {
        format!("{:.1}G", c / 1e9)
    } else if count >= 100_000_000 {
        format!("{:.0}M", c / 1e6)
    } else if count >= 1_000_000 {
        format!("{:.1}M", c / 1e6)
    } else if count >= 100_000 {
        format!("{:.0}K", c / 1e3)
    } else if count >= 10_000 {
        format!("{:.1}K", c / 1e3)
    } else {
        count.to_string()
    }
}

fn wood_tex(block: &str) -> String {
    let wood = crate::drawers::wood_of(block).unwrap_or("oak");
    let tex = if wood == "dark_oak" { "big_oak" } else { wood };
    format!("storagedrawers:block/drawers_{tex}_trim")
}

/// The packed light (16 x sky in bits 0..8, 16 x block in 8..16) of the cell beside `pos` on side `face`.
fn neighbour_light(host: &dyn ClientHost, pos: Pos, face: usize) -> u32 {
    let Some(level) = here(host) else { return 0xF0_00F0 };
    let p = step(pos, face);
    let sky = level.brightness(host, LightLayer::Sky, p).unwrap_or(15).clamp(0, 15) as u32;
    let block = level.brightness(host, LightLayer::Block, p).unwrap_or(0).clamp(0, 15) as u32;
    (sky * 16) | ((block * 16) << 8)
}

pub(crate) fn submit(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    learn_items(host);
    let Some(kind) = Kind::of(event.block) else { return };
    let d = Drawer::load(kind, event.entity.nbt());
    let (facing, rot) = orientation(host, event.state);
    let front_light = neighbour_light(host, event.pos, facing);
    let draw = &mut *event.draw;
    // Performance budget (0.1 ms a frame with many drawers): the front is drawn once and kept until the drawer's
    // state or contents change. So the quantify count draws at full strength (no fade by distance) and the
    // 48-block item cutoff is left to the block entity render range.
    draw.keep();
    if kind.framed() {
        draw.push();
        draw.set_light(front_light);
        framed::draw_drawer(host, draw, event.state, kind, &d);
        draw.pop();
    }
    draw.push();
    face_pose(draw, facing, rot);
    // Lit by the block in front, as Java's TESR (getLightBrightnessForSkyBlocks of the front neighbour): the drawer is
    // opaque, so its own cell has no light.
    draw.set_light(front_light);
    let front = if kind.half() { 0.0 } else { 0.5 };
    let panel = front - U;
    let n = kind.drawer_count();
    let rects = slot_rects(kind);
    // DrawersRenderer: the indicator, lock, void, tape and shroud marks.
    let status = d.status_level();
    if status > 0 && kind != Kind::Compacting {
        let off = format!("storagedrawers:block/indicator/indicator_{n}_off");
        let on = format!("storagedrawers:block/indicator/indicator_{n}_on");
        let (ind_start, ind_end) = if n == 4 { (0.140625, 0.359375) } else { (0.390625, 0.609375) };
        for (i, r) in rects.iter().enumerate().take(n) {
            let rect = [r[0], r[1], r[0] + r[2], r[1] + r[3]];
            front_quad_pos(draw, &off, rect, panel + 0.05 * U, 0xFFFFFF);
            if status == 1 {
                if d.max_capacity(i) > 0 && d.remaining(i) == 0 {
                    front_quad_pos(draw, &on, rect, panel + 0.06 * U, 0xFFFFE6);
                }
            } else {
                let x0 = r[0] + ind_start * 16.0;
                let w = (ind_end - ind_start) * 16.0;
                let cap = d.max_capacity(i);
                let count = d.count(i);
                let x1 = if cap == 0 || count == 0 {
                    x0
                } else {
                    let steps = 14.0f64;
                    let fill = ((steps * f64::from(count) / f64::from(cap)) / steps) as f32;
                    x0 + w * fill
                };
                if x1 > x0 {
                    front_quad_pos(draw, &on, [x0, r[1], x1, r[1] + r[3]], panel + 0.06 * U, 0xFFFFE6);
                }
            }
        }
    }
    let surface = front + 0.005 * U;
    let locked = d.is_locked(LOCK_POPULATED);
    let owned = d.owner.is_some();
    if locked || owned {
        let icon = match (locked, owned) {
            (true, true) => "storagedrawers:block/indicator/claim_lock_icon",
            (true, false) => "storagedrawers:block/indicator/lock_icon",
            _ => "storagedrawers:block/indicator/claim_icon",
        };
        front_quad(draw, icon, [7.5, 15.0, 8.5, 16.0], surface, [0.0, 0.0, 16.0, 16.0], 0xFFFFFF);
    }
    if d.is_void() {
        front_quad(draw, "storagedrawers:block/indicator/void_icon", [15.0, 15.0, 16.0, 16.0], surface, [0.0, 0.0, 16.0, 16.0], 0xFFFFFF);
    }
    if d.taped {
        front_quad_pos(draw, "storagedrawers:block/tape", [0.0, 0.0, 16.0, 16.0], surface, 0xFFFFFF);
    }
    if d.shrouded && !d.taped {
        let trim = if kind == Kind::Compacting { "storagedrawers:block/drawers_comp_trim".to_owned() } else { wood_tex(event.block) };
        let (w, h) = if n == 1 { (4.0, 4.0) } else { (2.0, 2.0) };
        for (i, r) in rects.iter().enumerate().take(n) {
            if d.is_empty(i) {
                continue;
            }
            let x = r[0] + (r[2] - w) / 2.0;
            let y = r[1] + (r[3] - h) / 2.0;
            front_quad_pos(draw, &trim, [x, y, x + w, y + h], panel + 0.05 * U, 0xFFFFFF);
        }
    }
    // TileEntityDrawersRenderer: the items, and the counts with the quantify key.
    // itemRenderDistance (48 blocks).
    if !d.shrouded && !d.taped {
        for i in 0..n {
            if !d.enabled(i) {
                continue;
            }
            let Some(proto) = d.proto(i) else { continue };
            let (ox, oy) = item_offset(n, i);
            let size = if n == 1 { 0.5 } else { 0.25 };
            let cu = ox * 16.0;
            let cv = 16.0 - (12.25 - oy + 8.0 * size);
            draw.push();
            draw.translate([cu * U - 0.5, cv * U - 0.5, panel + 0.004]);
            draw.scale([size, size, 0.0001]);
            let _ = draw.item(proto, ItemDisplayContext::Gui, None, i as i32);
            draw.pop();
        }
        // The counts fade out from 4 to 10 blocks.
        let alpha = 1.0f32;
        if d.quantified {
            for i in 0..n {
                if !d.enabled(i) || d.is_empty(i) {
                    continue;
                }
                let (tx, ty) = text_offset(n, i);
                let t = Text::literal(format_count(d.count(i)));
                draw.push();
                draw.translate([tx * U - 0.5, 0.5 - ty * U, panel + 0.006]);
                draw.scale([1.0 / 128.0, -1.0 / 128.0, 1.0 / 128.0]);
                let w = draw.text_width(&t);
                let a = ((255.0 * alpha) as u32) << 24;
                let _ = draw.text(&t, [-w / 2.0, 0.0], a | 0x00FF_FFFF, false, None);
                draw.pop();
            }
        }
    }
    draw.pop();
}

/// A framed trim in its materials.
pub(crate) fn submit_trim(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    learn_items(host);
    if event.block != "storagedrawers:framed_trim" {
        return;
    }
    // Lit by its brightest neighbour (the trim is opaque).
    let light = (0..6).map(|f| neighbour_light(host, event.pos, f)).max_by_key(|l| (l & 0xFF) + (l >> 8)).unwrap_or(0);
    let draw = &mut *event.draw;
    draw.keep();
    draw.set_light(light);
    framed::draw_trim(host, draw, event.state, event.entity.nbt());
}

// ---- The left click (MixinPlayerControllerMP)

/// Whether the attack is the drawer's: sends BlockClickMessage and keeps the block from being dug.
pub(crate) fn front_click(host: &mut dyn ClientHost, holding: bool) -> bool {
    let Some(CrosshairTarget::Block { pos, state, hit }) = host.crosshair_target() else { return false };
    let block = state_name(&*host, state);
    let Some(kind) = Kind::of(&block) else { return false };
    let p = [pos.x, pos.y, pos.z];
    let (facing, rot) = orientation(&*host, state);
    if face_of_normal(hit.face) != facing {
        return false;
    }
    let creative = host.local_player().is_some_and(|p| creative(&*host, p));
    let Some(level) = here(&*host) else { return false };
    let Some(entity) = host.block_entity(level, p) else { return creative };
    let nbt = entity.data(&*host).unwrap_or_default();
    let d = Drawer::load(kind, &nbt);
    let slot = slot_for_hit(kind, facing, rot, p, hit.point);
    if slot >= d.slots.len() || d.is_empty(slot) || !d.enabled(slot) {
        // An empty slot is dug as usual; a creative player's front click never breaks the drawer.
        return creative;
    }
    let invert = crate::config::invert_shift();
    let msg = format!(
        "{} {} {} {} {} {} {} {} {}",
        p[0],
        p[1],
        p[2],
        facing,
        hit.point[0],
        hit.point[1],
        hit.point[2],
        u8::from(invert),
        u8::from(holding && !creative)
    );
    let _ = host.send_payload_to_server(&PayloadId(crate::NET_CLICK.into()), PayloadBytes(msg.into_bytes()));
    true
}

/// The right click's answer on the client, from the same read-only checks the server makes: Success where the
/// server acts (so the held block isn't placed), else the item's own use (placing against a side).
pub(crate) fn client_use(host: &dyn ClientHost, click: &BlockClick<'_>, state: BlockState) -> Option<InteractionResult> {
    let id = click.stack.filter(|s| s.count() > 0).map(stack_id).unwrap_or_default();
    let sneak = host.local_player().is_some_and(|p| sneaking(host, p));
    let (facing, _) = orientation(host, state);
    let face = face_of_normal(click.hit.face);
    if !id.is_empty() {
        if (crate::drawers::is_trim_item(&id) && sneak) || Upgrade::of(&id).is_some() {
            return Some(InteractionResult::Success);
        }
        if matches!(
            id.as_str(),
            "storagedrawers:upgrade_lock" | "storagedrawers:shroud_key" | "storagedrawers:quantify_key" | "storagedrawers:personal_key"
        ) {
            return Some(InteractionResult::Success);
        }
    } else if sneak {
        return Some(InteractionResult::Success);
    }
    if face == facing { Some(InteractionResult::Success) } else { None }
}

// ---- Tooltips (ItemDrawers.addInformation)

pub(crate) fn tooltip(host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
    learn_items(host);
    let id = stack_id(event.stack);
    let Some(kind) = Kind::of(&id) else {
        if id == "storagedrawers:framed_trim" {
            materials_tooltip(host, event);
        } else {
            item_tooltip(host, event);
        }
        return;
    };
    if kind.framed() {
        // ItemCustomDrawers: the drawer's lines, then the materials.
        drawer_lines(host, event, kind, &id);
        materials_tooltip(host, event);
        return;
    }
    drawer_lines(host, event, kind, &id);
}

fn drawer_lines(host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>, kind: Kind, _id: &str) {
    let cap = crate::config::base_storage(kind);
    let data = custom_data(event.stack);
    let tile = data.as_ref().and_then(|c| get_c(c, "tile").cloned());
    let line = |key: &str, en: &str| lang(host, key, en);
    match tile {
        None => {
            let _ = event.lines.push((Text::literal(line("storageDrawers.drawers.description", "Stores up to %d stacks").replace("%d", &cap.to_string())), u32::MAX));
        }
        Some(t) => {
            let d = Drawer::load(kind, &t);
            let mult = d.effective_storage_multiplier();
            let stacks = cap * if d.is_downgraded() { 1 } else { mult };
            let _ = event.lines.push((Text::literal(line("storageDrawers.drawers.description", "Stores up to %d stacks").replace("%d", &stacks.to_string())), u32::MAX));
            if host.is_key_down("key.keyboard.left.shift") {
                let lock = if d.is_locked(LOCK_POPULATED) {
                    coloured(line("storageDrawers.drawers.sealed.locked", "Locked"), "yellow")
                } else {
                    coloured(line("storageDrawers.drawers.sealed.unlocked", "Unlocked"), "dark_gray")
                };
                let access = match d.owner {
                    Some(o) if Some(o) == host.local_player().map(|p| p.uuid()) => coloured(line("storageDrawers.drawers.sealed.access_owner", "Protected"), "green"),
                    Some(_) => coloured(line("storageDrawers.drawers.sealed.access_owner", "Protected"), "red"),
                    None => coloured(line("storageDrawers.drawers.sealed.access_public", "Public"), "dark_gray"),
                };
                let _ = event.lines.push((lock.append(coloured(", ", "dark_gray")).append(access), u32::MAX));
                let _ = event.lines.push((if d.shrouded {
                    coloured(line("storageDrawers.drawers.sealed.hideItemLabel", "Hide item label"), "white")
                } else {
                    coloured(line("storageDrawers.drawers.sealed.showItemLabel", "Show item label"), "dark_gray")
                }, u32::MAX));
                let _ = event.lines.push((if d.quantified {
                    coloured(line("storageDrawers.drawers.sealed.showItemQuantity", "Show item quantity"), "white")
                } else {
                    coloured(line("storageDrawers.drawers.sealed.hideItemQuantity", "Hide item quantity"), "dark_gray")
                }, u32::MAX));
                let _ = event.lines.push((coloured(line("storageDrawers.drawers.sealed.drawerList", "Drawers:"), "gray"), u32::MAX));
                for i in 0..d.slots.len() {
                    let head = coloured(format!(" #{}: ", i + 1), "yellow");
                    match d.proto(i) {
                        Some(p) => {
                            let name = host.hover_name(p).unwrap_or_else(|_| Text::literal(stack_id(p)));
                            let count = if kind == Kind::Compacting { d.count(i) } else { d.slots[i].count };
                            let limit = d.slots[i].limit.max(1);
                            let text = if count >= limit {
                                format!(" {}x{} + {}", count / limit, limit, count % limit)
                            } else {
                                format!(" {count}")
                            };
                            let _ = event.lines.push((head.append(name).append(Text::literal(text)), u32::MAX));
                        }
                        None => {
                            let _ = event.lines.push((head.append(coloured(line("storageDrawers.drawers.sealed.drawerEmpty", "Empty"), "dark_gray")), u32::MAX));
                        }
                    }
                }
                let _ = event.lines.push((coloured(line("storageDrawers.drawers.sealed.upgradeList", "Upgrades:"), "gray"), u32::MAX));
                let mut any = false;
                for u in d.upgrades.iter().flatten() {
                    any = true;
                    let name = host.hover_name(u).unwrap_or_else(|_| Text::literal(stack_id(u)));
                    let _ = event.lines.push((coloured("  - ", "yellow").append(name), u32::MAX));
                }
                if !any {
                    let _ = event.lines.push((coloured(format!("  {}", line("storageDrawers.drawers.sealed.upgradeNone", "None")), "dark_gray"), u32::MAX));
                }
            } else {
                let _ = event.lines.push((coloured(line("storageDrawers.drawers.sealed", "Sealed"), "yellow"), u32::MAX));
                let _ = event.lines.push((coloured(line("storageDrawers.drawers.sealed.descriptionShift", "Hold Shift for details"), "dark_gray"), u32::MAX));
            }
        }
    }
}

mod framed {
    //! Framed drawers and trim (BlockDrawersCustom, DrawersCustomRenderer, CommonFramingRenderer): the drawer's
    //! boxes in the chosen materials' textures (side, trim, front), with the handle and shading overlays. Without
    //! a side material the raw (unframed) model is drawn.

    use super::*;

    fn f(s: &str) -> Option<CubeFace<'_>> {
        Some(CubeFace::new(s))
    }

    fn sprite_of(host: &dyn ClientHost, m: &ItemStack, face: usize) -> Option<String> {
        let id = stack_id(m);
        let state = host.block_state_id(&id)?;
        let sprites = host.block_sprites(&[state]).into_iter().next().flatten()?;
        let side = sprites.sides.get(face)?;
        side.iter().find(|f| f.inset == 0.0).or_else(|| side.first()).map(|f| f.texture.clone())
    }

    fn base_turn(draw: &mut dyn BlockEntityDrawContext, facing: usize, rot: i32) {
        let c = [0.5, 0.5, 0.5];
        let (y, x) = turns(facing, rot);
        if y != 0 {
            draw.rotate_about([0.0, 1.0, 0.0], -90.0 * y as f32, c);
        }
        if x != 0 {
            draw.rotate_about([1.0, 0.0, 0.0], -90.0 * x as f32, c);
        }
    }

    pub(super) fn draw_drawer(host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, state: BlockState, kind: Kind, d: &Drawer) {
        let (facing, rot) = orientation(host, state);
        let Some(side_m) = d.mat_side.as_ref() else {
            let _ = draw.block(state);
            return;
        };
        let side = sprite_of(host, side_m, 2).unwrap_or_else(|| "storagedrawers:block/drawers_raw_side".to_owned());
        let trim = d.mat_trim.as_ref().and_then(|m| sprite_of(host, m, 2)).unwrap_or_else(|| side.clone());
        let front = d.mat_front.as_ref().and_then(|m| sprite_of(host, m, 2)).unwrap_or_else(|| side.clone());
        let n = kind.drawer_count();
        base_turn(draw, facing, rot);
        let z0: f32 = if kind.half() { 8.0 } else { 0.0 };
        // The body (its front left open), in the side material.
        let _ = draw.cube([0.0, 0.0, z0], [16.0, 16.0, 16.0], [f(&side), f(&side), None, f(&side), f(&side), f(&side)], 0xFFFFFF);
        // The front panel, recessed a pixel, in the front material.
        let _ = draw.cube([1.0, 1.0, z0 + 1.0], [15.0, 15.0, z0 + 1.0], [None, None, f(&front), None, None, None], 0xFFFFFF);
        // The trim frame.
        let bars: [([f32; 3], [f32; 3], usize); 4] = [
            ([0.0, 15.0, z0], [16.0, 16.0, z0 + 1.0], 0),
            ([0.0, 0.0, z0], [16.0, 1.0, z0 + 1.0], 1),
            ([0.0, 1.0, z0], [1.0, 15.0, z0 + 1.0], 5),
            ([15.0, 1.0, z0], [16.0, 15.0, z0 + 1.0], 4),
        ];
        for (from, to, inner) in bars {
            let mut faces: [Option<CubeFace<'_>>; 6] = [None, None, f(&trim), None, None, None];
            faces[inner] = f(&trim);
            let _ = draw.cube(from, to, faces, 0xFFFFFF);
        }
        // The divider trim between drawers and the handles and shading (the overlay textures).
        let overlays = [
            format!("storagedrawers:block/overlay/shading_trim_{n}"),
            format!("storagedrawers:block/overlay/shading_face_{n}"),
            format!("storagedrawers:block/overlay/handle_{n}"),
        ];
        for (i, o) in overlays.iter().enumerate() {
            let z = z0 + 1.0 - 0.01 * (i as f32 + 1.0);
            let _ = draw.cube([0.0, 0.0, z], [16.0, 16.0, z], [None, None, f(o), None, None, None], 0xFFFFFF);
        }
        let bold = format!("storagedrawers:block/overlay/shading_boldtrim_{n}");
        let _ = draw.cube([0.0, 0.0, z0 - 0.01], [16.0, 16.0, z0 - 0.01], [None, None, f(&bold), None, None, None], 0xFFFFFF);
    }

    pub(super) fn draw_trim(host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, state: BlockState, nbt: &Compound) {
        let side_m = get_c(nbt, "MatS").and_then(stack_from_nbt);
        let Some(side_m) = side_m else {
            let _ = draw.block(state);
            return;
        };
        let side = sprite_of(host, &side_m, 2).unwrap_or_else(|| "storagedrawers:block/drawers_raw_side".to_owned());
        let trim = get_c(nbt, "MatT").and_then(stack_from_nbt).and_then(|m| sprite_of(host, &m, 2)).unwrap_or_else(|| side.clone());
        let _ = draw.cube([1.0, 1.0, 1.0], [15.0, 15.0, 15.0], std::array::from_fn(|_| f(&side)), 0xFFFFFF);
        let _ = draw.cube([0.0, 0.0, 0.0], [16.0, 16.0, 16.0], std::array::from_fn(|_| f(&trim)), 0xFFFFFF);
    }
}

/// The upgrades', keys', tape's and controller's lines (each item's addInformation).
pub(crate) fn item_tooltip(host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
    let id = stack_id(event.stack);
    let grey = |t: String| (coloured(t, "gray"), u32::MAX);
    if let Some(Upgrade::Storage(l)) = Upgrade::of(&id) {
        let mult = crate::config::storage_multiplier(l);
        let t = lang(host, "storageDrawers.upgrade.description", "Increases storage to %d times base value").replace("%d", &mult.to_string());
        let _ = event.lines.push(grey(t));
        return;
    }
    let key = match id.as_str() {
        "storagedrawers:upgrade_status_1" => "item.storagedrawers.upgradeStatus.level1.description",
        "storagedrawers:upgrade_status_2" => "item.storagedrawers.upgradeStatus.level2.description",
        "storagedrawers:upgrade_void" => "item.storagedrawers.upgradeVoid.description",
        "storagedrawers:upgrade_creative_store" => "item.storagedrawers.upgradeCreative.store.description",
        "storagedrawers:upgrade_creative_vend" => "item.storagedrawers.upgradeCreative.vend.description",
        "storagedrawers:upgrade_redstone_combined" => "item.storagedrawers.upgradeRedstone.combined.description",
        "storagedrawers:upgrade_redstone_max" => "item.storagedrawers.upgradeRedstone.max.description",
        "storagedrawers:upgrade_redstone_min" => "item.storagedrawers.upgradeRedstone.min.description",
        "storagedrawers:upgrade_downgrade" => "item.storagedrawers.upgradeDowngrade.description",
        "storagedrawers:upgrade_lock" => "item.storagedrawers.upgradeLock.description",
        "storagedrawers:shroud_key" => "item.storagedrawers.shroudKey.description",
        "storagedrawers:quantify_key" => "item.storagedrawers.quantifyKey.description",
        "storagedrawers:personal_key" => "item.storagedrawers.personalKey.default.description",
        "storagedrawers:tape" => "item.storagedrawers.tape.description",
        "storagedrawers:controller" => "storageDrawers.controller.description",
        _ => return,
    };
    if let Some(t) = host.translate(key) {
        let _ = event.lines.push(grey(t));
    }
}

/// ItemCustomDrawers / ItemCustomTrim: the materials list.
pub(crate) fn materials_tooltip(host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
    let c = custom_data(event.stack).unwrap_or_default();
    let mats: Vec<(&str, &str, Option<ItemStack>)> = vec![
        ("storageDrawers.drawers.sealed.materialSide", "Side:", get_c(&c, "MatS").and_then(stack_from_nbt)),
        ("storageDrawers.drawers.sealed.materialTrim", "Trim:", get_c(&c, "MatT").and_then(stack_from_nbt)),
        ("storageDrawers.drawers.sealed.materialFront", "Front:", get_c(&c, "MatF").and_then(stack_from_nbt)),
    ];
    let _ = event.lines.push((coloured(lang(host, "storageDrawers.drawers.sealed.materialList", "Materials:"), "gray"), u32::MAX));
    if mats.iter().all(|m| m.2.is_none()) {
        let _ = event.lines.push((coloured(format!("  {}", lang(host, "storageDrawers.drawers.sealed.materialNone", "<None>")), "dark_gray"), u32::MAX));
        return;
    }
    let framed_trim = stack_id(event.stack) == "storagedrawers:framed_trim";
    for (k, en, m) in mats {
        if framed_trim && k.ends_with("materialFront") {
            continue;
        }
        let name = match &m {
            Some(s) => host.hover_name(s).unwrap_or_else(|_| Text::literal(stack_id(s))),
            None => coloured(lang(host, "storageDrawers.drawers.sealed.materialNone", "<None>"), "dark_gray"),
        };
        let _ = event.lines.push((coloured(format!("  {} ", lang(host, k, en)), "yellow").append(name), u32::MAX));
    }
}
