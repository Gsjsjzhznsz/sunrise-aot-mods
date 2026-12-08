//! The Tome of Peritia (ItemExperienceBook): holds experience. Used, it gives the player what their next level
//! needs (or all it has); sneak-used, it takes the player's progress in this level (or a whole level when there is
//! none). Stored in `experience`; the level-up sound every fifth level.

use crate::util::*;
use mod_api::*;

pub const TOME: &str = "bloodmagic:experiencebook";

/// getExperienceForNextLevel.
pub fn for_next_level(level: i32) -> i32 {
    if level < 16 {
        2 * level + 7
    } else if level < 31 {
        5 * level - 38
    } else {
        9 * level - 158
    }
}

/// getExperienceForLevel.
pub fn for_level(level: i32) -> i32 {
    if level >= 21863 {
        return i32::MAX;
    }
    (0..level.max(0)).map(for_next_level).sum()
}

fn parabola(a: f64, b: f64, c: f64) -> f64 {
    (-b + (b * b - 4.0 * a * c).sqrt()) / (2.0 * a)
}

/// getLevelForExperience.
pub fn level_for(exp: f64) -> i32 {
    let l = if exp <= 352.0 {
        parabola(1.0, 6.0, -exp)
    } else if exp <= 1507.0 {
        parabola(2.5, -40.5, 360.0 - exp)
    } else {
        parabola(4.5, -162.5, 2220.0 - exp)
    };
    l.floor() as i32
}

/// addPlayerXP: the player's experience set to `points` more (or less), level and progress following.
fn add_xp(host: &mut dyn ServerHost, p: PlayerRef, amount: i32) {
    let Some(xp) = p.experience(&*host) else { return };
    let needed = p.xp_needed_for_next_level(&*host).unwrap_or_else(|| for_next_level(xp.level));
    let current = for_level(xp.level) + (xp.progress * needed as f32) as i32;
    let experience = (current + amount).max(0);
    let level = level_for(f64::from(experience));
    let _ = p.set_total_experience(host, experience);
    let _ = p.set_experience_levels(host, level);
    let _ = p.set_experience_points(host, experience - for_level(level));
}

/// use on the server.
pub fn use_tome(host: &mut dyn ServerHost, player: u128, hand: Hand) -> Option<InteractionResult> {
    let p = host.player(player)?;
    let stack = crate::orbs::held(host, player, hand)?;
    let stored = get_d(&custom_data(&stack), "experience");
    let xp = p.experience(&*host)?;
    let needed_now = p.xp_needed_for_next_level(&*host).unwrap_or_else(|| for_next_level(xp.level));
    let new_stored = if p.entity().is_shift_key_down(&*host).unwrap_or(false) {
        // absorbOneLevelExpFromPlayer.
        if xp.progress > 0.0 {
            let take = (xp.progress * needed_now as f32) as i32;
            if take <= 0 {
                return Some(InteractionResult::Success);
            }
            add_xp(host, p, -take);
            stored + f64::from(take)
        } else if xp.level > 0 {
            let take = for_next_level(xp.level - 1);
            add_xp(host, p, -take);
            stored + f64::from(take)
        } else {
            return Some(InteractionResult::Success);
        }
    } else {
        // giveOneLevelExpToPlayer.
        let need = ((1.0 - xp.progress) * for_next_level(xp.level) as f32).ceil() as i32;
        if stored as f32 >= need as f32 {
            add_xp(host, p, need);
            if let Some(after) = p.experience(&*host)
                && after.level % 5 == 0
                && let (Some(level), Some(at)) = (p.level(&*host), p.entity().position(&*host))
            {
                let f = if after.level > 30 { 1.0 } else { after.level as f32 / 30.0 };
                let _ = level.play_sound(host, "minecraft:entity.player.levelup", at, SoundSource::Players, f * 0.75, 1.0, None);
            }
            stored - f64::from(need)
        } else {
            add_xp(host, p, stored as i32);
            0.0
        }
    };
    crate::orbs::edit_held_tag(host, player, hand, |t| set_d(t, "experience", new_stored));
    Some(InteractionResult::Success)
}

/// appendHoverText.
pub fn tooltip(stack: &ItemStack) -> Vec<Text> {
    let mut lines = vec![crate::sigils::gray(Text::translate("tooltip.bloodmagic.experienceTome", Vec::new()))];
    let tag = custom_data(stack);
    if !tag.is_empty() {
        let stored = get_d(&tag, "experience");
        lines.push(crate::sigils::gray(Text::translate("tooltip.bloodmagic.experienceTome.exp", vec![Text::literal((stored as i32).to_string())])));
        lines.push(crate::sigils::gray(Text::translate("tooltip.bloodmagic.experienceTome.expLevel", vec![Text::literal(level_for(stored).to_string())])));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_math_matches_vanilla() {
        assert_eq!(for_level(0), 0);
        assert_eq!(for_level(1), 7);
        assert_eq!(for_level(16), 352);
        assert_eq!(for_level(30), 1395);
        assert_eq!(level_for(352.0), 16);
        assert_eq!(level_for(1395.0), 30);
        assert_eq!(level_for(6.0), 0);
    }
}
