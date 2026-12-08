//! Materials (01): ore drops, the dragon's dust shower, and checks that the generated content says what the spec says
//! (loot tables, smelting recipes, stack sizes).

use super::Rng;

/// Ore drop without Silk Touch: 2..4 dust, then Fortune's uniform bonus 0..level.
pub fn ore_dust(rng: &mut Rng, fortune: i64) -> i64 {
    rng.range(2, 4) + if fortune > 0 { rng.range(0, fortune) } else { 0 }
}

/// Ore XP without Silk Touch: 5..12.
pub fn ore_xp(rng: &mut Rng) -> i64 {
    rng.range(5, 12)
}

/// The dust shower: N = floor(0.9 M + U 0.2 M), U in [0, 1).
pub fn dust_count(m: i64, u: f64) -> i64 {
    (0.9 * m as f64 + u * 0.2 * m as f64).floor() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T-MAT-1: 2..4 dust (every value seen over 1000 trials), 5..12 XP.
    #[test]
    fn t_mat_1_ore_drops() {
        let mut rng = Rng(99);
        let mut seen = [false; 5];
        for _ in 0..1000 {
            let n = ore_dust(&mut rng, 0);
            assert!((2..=4).contains(&n));
            seen[n as usize] = true;
            assert!((5..=12).contains(&ore_xp(&mut rng)));
        }
        assert!(seen[2] && seen[3] && seen[4]);
    }

    /// T-MAT-2: Fortune III gives 2..7.
    #[test]
    fn t_mat_2_fortune() {
        let mut rng = Rng(5);
        let mut max = 0;
        for _ in 0..2000 {
            let n = ore_dust(&mut rng, 3);
            assert!((2..=7).contains(&n));
            max = max.max(n);
        }
        assert_eq!(max, 7);
    }

    /// The loot table the content generator wrote matches T-MAT-1..3 (26.3 format): silk touch drops the ore; else
    /// 2..4 dust with Fortune's uniform bonus and explosion decay.
    #[test]
    fn t_mat_1_3_loot_table_data() {
        let t = include_str!("../../data/sunnyevolution/loot_table/blocks/solarium_ore.json");
        assert!(t.contains("\"minecraft:tool/can_silk_touch\""));
        assert!(t.contains("\"sunnyevolution:solarium_ore\""));
        assert!(t.contains("\"min\": 2.0") && t.contains("\"max\": 4.0"));
        assert!(t.contains("minecraft:uniform_bonus_count") && t.contains("minecraft:explosion_decay"));
    }

    /// T-MAT-4: dust smelts in 200 ticks for 0 XP; ore for 1.0 XP.
    #[test]
    fn t_mat_4_smelting_data() {
        let dust = include_str!("../../data/sunnyevolution/recipe/components/solarium_ingot.json");
        let ore = include_str!("../../data/sunnyevolution/recipe/components/solarium_ingot_2.json");
        for t in [dust, ore] {
            assert!(t.contains("\"minecraft:smelting\"") && t.contains("\"cookingtime\": 200"));
        }
        assert!(dust.contains("#c:dusts/solarium") && dust.contains("\"experience\": 0.0"));
        assert!(ore.contains("#c:ores/solarium") && ore.contains("\"experience\": 1.0"));
    }

    /// T-MAT-5: 57..70 dust for M = 64.
    #[test]
    fn t_mat_5_dust_count() {
        assert_eq!(dust_count(64, 0.0), 57);
        assert_eq!(dust_count(64, 0.9999999), 70);
        assert_eq!(dust_count(0, 0.5), 0);
    }

    /// T-TL-33: stack limits from the item declarations: tools, capacitors, linker and energy link modules 1; other
    /// modules (and everything else) 64.
    #[test]
    fn t_tl_33_stack_sizes() {
        let one = [
            include_str!("../../data/sunnyevolution/sunrise/item/node_linker.json"),
            include_str!("../../data/sunnyevolution/sunrise/item/corona_pickaxe.json"),
            include_str!("../../data/sunnyevolution/sunrise/item/eclipse_capacitor.json"),
            include_str!("../../data/sunnyevolution/sunrise/item/radiant_energy_link_module.json"),
            include_str!("../../data/sunnyevolution/sunrise/item/creative_capacitor.json"),
            include_str!("../../data/sunnyevolution/sunrise/item/radiant_staff.json"),
        ];
        for t in one {
            assert!(t.contains("\"max_stack_size\": 1"), "{t}");
        }
        let many = [
            include_str!("../../data/sunnyevolution/sunrise/item/corona_energy_module.json"),
            include_str!("../../data/sunnyevolution/sunrise/item/solarium_ingot.json"),
            include_str!("../../data/sunnyevolution/sunrise/item/corona_core.json"),
        ];
        for t in many {
            assert!(!t.contains("max_stack_size"), "{t}");
        }
    }

    /// 01: solarium blocks are explosion-proof (600) and wither/dragon-proof.
    #[test]
    fn solarium_block_data() {
        let b = include_str!("../../data/sunnyevolution/sunrise/block/solarium_block.json");
        assert!(b.contains("\"hardness\": 30.0") && b.contains("\"explosion_resistance\": 600.0"));
        let w = include_str!("../../data/minecraft/tags/block/wither_immune.json");
        assert!(w.contains("sunnyevolution:solarium_block") && w.contains("sunnyevolution:radiant_solarium_block"));
    }
}
