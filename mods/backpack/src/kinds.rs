//! The items (ItemsBackpack, ItemBackpack, ItemWorkbenchBackpack, ItemLeather): what 1.7.10 told apart by damage
//! (tier * 100 + colour; 31999 the ender backpack; 17 and 217 the workbench ones) is one item id each here.

pub const NS: &str = "backpack";
pub const BOUND_LEATHER: &str = "backpack:bound_leather";
pub const TANNED_LEATHER: &str = "backpack:tanned_leather";

/// ItemsBackpack.BACKPACK_COLORS without the plain one, as 26.3 spells them (and their dyes).
pub const COLORS: [&str; 16] = [
    "black", "red", "green", "brown", "blue", "purple", "cyan", "light_gray", "gray", "pink", "lime", "yellow",
    "light_blue", "magenta", "orange", "white",
];
pub const TIERS: [&str; 3] = ["", "medium", "big"];

/// What a backpack item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A backpack: tier 0 small, 1 medium, 2 big; colour 0 leather, 1..=16 COLORS.
    Normal { tier: u8, color: u8 },
    Ender,
    /// The workbench backpack: big or not.
    Workbench { big: bool },
}

impl Kind {
    /// The 1.7.10 damage (the worn model's colour and size, BackpackModelWorker).
    pub fn meta(self) -> i32 {
        match self {
            Kind::Normal { tier, color } => i32::from(tier) * 100 + i32::from(color),
            Kind::Ender => 31999,
            Kind::Workbench { big } => if big { 217 } else { 17 },
        }
    }

    pub fn from_meta(meta: i32) -> Option<Kind> {
        match meta {
            31999 => Some(Kind::Ender),
            17 => Some(Kind::Workbench { big: false }),
            217 => Some(Kind::Workbench { big: true }),
            m if (0..300).contains(&m) && m % 100 < 17 => Some(Kind::Normal { tier: (m / 100) as u8, color: (m % 100) as u8 }),
            _ => None,
        }
    }

    /// BackpackUtil.getTier.
    pub fn tier(self) -> u8 {
        match self {
            Kind::Normal { tier, .. } => tier,
            Kind::Ender => 0,
            Kind::Workbench { big } => if big { 2 } else { 0 },
        }
    }

    /// BackpackUtil.getType: 1 a backpack (ender included), 2 a workbench backpack.
    pub fn save_type(self) -> i8 {
        match self {
            Kind::Workbench { .. } => 2,
            _ => 1,
        }
    }

    /// BackpackSave.getSize with GT: New Horizons' configuration (backpackSlotsS/M/L 36, 63, 90: the sizes the GTNH
    /// fork's tooltip, `36 + tier * 27`, states).
    pub fn size(self) -> usize {
        match self {
            Kind::Normal { tier: 0, .. } => 36,
            Kind::Normal { tier: 1, .. } => 63,
            Kind::Normal { .. } => 90,
            Kind::Ender => 27,
            Kind::Workbench { big } => if big { 18 } else { 9 },
        }
    }

    pub fn id(self) -> String {
        match self {
            Kind::Normal { tier, color } => {
                let mut s = String::from("backpack:backpack");
                if color > 0 {
                    s.push('_');
                    s.push_str(COLORS[usize::from(color) - 1]);
                }
                if tier > 0 {
                    s.push('_');
                    s.push_str(TIERS[usize::from(tier)]);
                }
                s
            }
            Kind::Ender => "backpack:backpack_ender".into(),
            Kind::Workbench { big } => if big { "backpack:workbench_backpack_big".into() } else { "backpack:workbench_backpack".into() },
        }
    }

    pub fn from_id(id: &str) -> Option<Kind> {
        let rest = id.strip_prefix("backpack:")?;
        match rest {
            "backpack_ender" => return Some(Kind::Ender),
            "workbench_backpack" => return Some(Kind::Workbench { big: false }),
            "workbench_backpack_big" => return Some(Kind::Workbench { big: true }),
            _ => {}
        }
        let mut rest = rest.strip_prefix("backpack")?;
        let mut tier = 0;
        for (t, name) in TIERS.iter().enumerate().skip(1) {
            if let Some(r) = rest.strip_suffix(&format!("_{name}")) {
                tier = t as u8;
                rest = r;
                break;
            }
        }
        if rest.is_empty() {
            return Some(Kind::Normal { tier, color: 0 });
        }
        let c = rest.strip_prefix('_')?;
        let color = COLORS.iter().position(|x| *x == c)? as u8 + 1;
        Some(Kind::Normal { tier, color })
    }

    /// Every backpack item, in getSubItems' order.
    pub fn all() -> Vec<Kind> {
        let mut v = Vec::new();
        for tier in 0..3 {
            for color in 0..17 {
                v.push(Kind::Normal { tier, color });
            }
        }
        v.push(Kind::Ender);
        v.push(Kind::Workbench { big: false });
        v.push(Kind::Workbench { big: true });
        v
    }

    /// The model colour (BackpackModelWorker.backpackColors).
    pub fn model_color(self) -> [f32; 3] {
        const C: [[f32; 3]; 18] = [
            [0.6, 0.3, 0.1],
            [0.1, 0.1, 0.1],
            [0.6, 0.2, 0.2],
            [0.4, 0.5, 0.2],
            [0.4, 0.3, 0.2],
            [0.2, 0.3, 0.7],
            [0.5, 0.25, 0.7],
            [0.3, 0.5, 0.6],
            [0.6, 0.6, 0.6],
            [0.3, 0.3, 0.3],
            [0.95, 0.5, 0.65],
            [0.5, 0.8, 0.1],
            [0.9, 0.9, 0.2],
            [0.4, 0.6, 0.85],
            [0.7, 0.3, 0.85],
            [0.85, 0.5, 0.2],
            [1.0, 1.0, 1.0],
            [0.1, 0.2, 0.2],
        ];
        match self {
            Kind::Ender => C[17],
            Kind::Workbench { .. } => C[0],
            Kind::Normal { color, .. } => C[usize::from(color)],
        }
    }

    /// The model size (BackpackModelWorker.getModel: S, M or L; the ender one is small).
    pub fn model_index(self) -> usize {
        match self {
            Kind::Ender => 0,
            _ => usize::from(self.tier()),
        }
    }
}

/// BackpackSave.getSlotsPerRow: 9 up to 63 slots (7 rows); past that the widest-first exact rectangle of 3 to 7
/// rows and 9 to 19 columns, else the first column count that fits 7 rows.
pub fn slots_per_row(size: usize) -> usize {
    if size <= 63 {
        return 9;
    }
    for rows in (3..=7).rev() {
        if size % rows == 0 && (9..=19).contains(&(size / rows)) {
            return size / rows;
        }
    }
    (9..=19).find(|c| size.div_ceil(*c) <= 7).unwrap_or(19)
}

/// The translation key of a backpack item's name.
pub fn name_key(id: &str) -> String {
    format!("item.{}", id.replace(':', "."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_metas_round_trip() {
        let all = Kind::all();
        assert_eq!(all.len(), 54);
        for k in all {
            assert_eq!(Kind::from_id(&k.id()), Some(k), "{}", k.id());
            assert_eq!(Kind::from_meta(k.meta()), Some(k));
        }
        assert_eq!(Kind::from_id("backpack:backpack_light_gray_medium"), Some(Kind::Normal { tier: 1, color: 8 }));
        assert_eq!(Kind::from_id("backpack:bound_leather"), None);
        assert_eq!(Kind::Normal { tier: 2, color: 3 }.size(), 90);
        assert_eq!(slots_per_row(36), 9);
        assert_eq!(slots_per_row(63), 9);
        assert_eq!(slots_per_row(90), 15);
        assert_eq!(slots_per_row(128), 19);
        assert_eq!(Kind::Workbench { big: true }.size(), 18);
    }
}
