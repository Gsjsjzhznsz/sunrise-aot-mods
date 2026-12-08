//! Energy amounts (00-index.md "Energy unit"): 64-bit stores, the tier-8 vault's unlimited store, and the
//! 32-bit edges where Sunrise's energy interface meets other mods.

/// The largest amount any single 32-bit call carries (00: "clamped to 0..2^31 - 1 per call").
pub const EDGE_MAX: i64 = i32::MAX as i64;
/// A pylon may repeat a full 32-bit call this many times per side per tick (00, our rule).
pub const EDGE_REPEATS: u32 = 64;

/// Clamp an amount for one call across the 32-bit edge.
pub fn clamp_edge(amount: i64) -> i32 {
    amount.clamp(0, EDGE_MAX) as i32
}

/// Clamp a reported stored/capacity value for the 32-bit edge.
pub fn report_edge(value: i64) -> i32 {
    clamp_edge(value)
}

/// A 64-bit energy store (items, nodes, machines, vaults of tiers 1..7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Store {
    pub stored: i64,
    pub capacity: i64,
    pub max_in: i64,
    pub max_out: i64,
}

impl Store {
    pub fn new(capacity: i64, max_in: i64, max_out: i64) -> Self {
        Store { stored: 0, capacity, max_in, max_out }
    }
    /// Accept up to `amount` (limited by max_in and free space); returns what was taken.
    pub fn receive(&mut self, amount: i64, simulate: bool) -> i64 {
        let n = amount.max(0).min(self.max_in).min(self.capacity - self.stored).max(0);
        if !simulate {
            self.stored += n;
        }
        n
    }
    /// Give up to `amount` (limited by max_out and what is stored); returns what was given.
    pub fn extract(&mut self, amount: i64, simulate: bool) -> i64 {
        let n = amount.max(0).min(self.max_out).min(self.stored).max(0);
        if !simulate {
            self.stored -= n;
        }
        n
    }
    pub fn free(&self) -> i64 {
        (self.capacity - self.stored).max(0)
    }
    pub fn fraction(&self) -> f64 {
        if self.capacity <= 0 { 0.0 } else { self.stored as f64 / self.capacity as f64 }
    }
}

/// The vault's store: 64-bit capacities for tiers 1..7, unlimited for tier 8 (03 "Capacity per vault tier").
/// Kept as a u128 plus an overflow counter, so even 2^128 E and more never wraps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BigStore {
    pub low: u128,
    pub overflow: u64,
    /// None = unlimited.
    pub capacity: Option<i64>,
}

impl BigStore {
    pub fn new(capacity: Option<i64>) -> Self {
        BigStore { low: 0, overflow: 0, capacity }
    }
    pub fn is_unlimited(&self) -> bool {
        self.capacity.is_none()
    }
    /// The exact stored amount, when it fits in u128.
    pub fn exact(&self) -> Option<u128> {
        (self.overflow == 0).then_some(self.low)
    }
    /// Stored as seen by others: capped at 2^63 - 1.
    pub fn stored_i64(&self) -> i64 {
        if self.overflow > 0 || self.low > i64::MAX as u128 { i64::MAX } else { self.low as i64 }
    }
    /// Free space as an i64 (unlimited: i64::MAX).
    pub fn free_i64(&self) -> i64 {
        match self.capacity {
            None => i64::MAX,
            Some(c) => (c as i128 - self.low as i128).clamp(0, i64::MAX as i128) as i64,
        }
    }
    /// "Available to send": the stored amount, but (2^63-1)/2 once it exceeds a 64-bit value (03).
    pub fn available(&self) -> i64 {
        if self.overflow > 0 || self.low > i64::MAX as u128 { i64::MAX / 2 } else { self.low as i64 }
    }
    pub fn receive(&mut self, amount: i64, simulate: bool) -> i64 {
        let n = amount.max(0).min(self.free_i64());
        if !simulate && n > 0 {
            let (v, o) = self.low.overflowing_add(n as u128);
            self.low = v;
            if o {
                self.overflow += 1;
            }
        }
        n
    }
    pub fn extract(&mut self, amount: i64, simulate: bool) -> i64 {
        let n = amount.max(0).min(self.available());
        if !simulate && n > 0 {
            let (v, b) = self.low.overflowing_sub(n as u128);
            self.low = v;
            if b {
                self.overflow -= 1;
            }
        }
        n
    }
    /// Fill fraction from the real value. Tier 8 has no capacity: 0 (the bar uses an energy target instead).
    pub fn fraction(&self) -> f64 {
        match self.capacity {
            Some(c) if c > 0 => (self.low as f64 / c as f64).min(1.0),
            _ => 0.0,
        }
    }
    /// The exact amount as decimal text (for screens and saves), overflow included.
    pub fn to_decimal(&self) -> String {
        if self.overflow == 0 {
            return self.low.to_string();
        }
        // value = overflow * 2^128 + low, in base 10 by long arithmetic on u32 limbs.
        let mut limbs: Vec<u32> = Vec::new();
        let mut o = self.overflow as u128;
        let mut l = self.low;
        for _ in 0..4 {
            limbs.push(l as u32);
            l >>= 32;
        }
        while o > 0 {
            limbs.push(o as u32);
            o >>= 32;
        }
        let mut digits = Vec::new();
        while limbs.iter().any(|&x| x != 0) {
            let mut rem: u64 = 0;
            for limb in limbs.iter_mut().rev() {
                let cur = (rem << 32) | *limb as u64;
                *limb = (cur / 10) as u32;
                rem = cur % 10;
            }
            digits.push(b'0' + rem as u8);
        }
        digits.reverse();
        String::from_utf8(digits).unwrap()
    }
    /// Read back what `to_decimal` wrote (tier-8 values beyond u128 included).
    pub fn set_decimal(&mut self, text: &str) -> bool {
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let mut low: u128 = 0;
        let mut overflow: u64 = 0;
        for b in text.bytes() {
            let d = (b - b'0') as u128;
            // (overflow * 2^128 + low) * 10 + d
            let (lo_hi, lo_lo) = mul10(low);
            let (v, c) = lo_lo.overflowing_add(d);
            low = v;
            overflow = overflow.saturating_mul(10).saturating_add(lo_hi as u64 + c as u64);
        }
        self.low = low;
        self.overflow = overflow;
        true
    }
}

/// x * 10 as (high carry, low 128 bits).
fn mul10(x: u128) -> (u128, u128) {
    let lo = x as u64 as u128 * 10;
    let hi = (x >> 64) * 10 + (lo >> 64);
    ((hi >> 64), (hi << 64) | (lo as u64 as u128))
}

/// Short display: "45.5M", "1.64G" ... (our own formatting; exact numbers on Shift).
pub fn short(value: f64) -> String {
    const UNITS: [&str; 7] = ["", "K", "M", "G", "T", "P", "E"];
    let mut v = value;
    let mut i = 0;
    while v.abs() >= 1000.0 && i < UNITS.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    if i == 0 { format!("{}", value as i64) } else { format!("{:.2}{}", v, UNITS[i]) }
}

/// Exact number with thousands separators.
pub fn grouped(text: &str) -> String {
    let neg = text.starts_with('-');
    let digits: Vec<char> = text.trim_start_matches('-').chars().collect();
    let mut out = String::new();
    for (i, c) in digits.iter().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*c);
    }
    if neg { format!("-{out}") } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T-VLT-11: a tier-8 store takes 2^63 + 10 exactly, offers (2^63-1)/2, never overflows.
    #[test]
    fn t_vlt_11_unlimited_store() {
        let mut s = BigStore::new(None);
        assert_eq!(s.receive(i64::MAX, false), i64::MAX);
        assert_eq!(s.receive(11, false), 11);
        assert_eq!(s.exact(), Some((1u128 << 63) + 10));
        assert_eq!(s.stored_i64(), i64::MAX);
        assert_eq!(s.available(), i64::MAX / 2);
        // Far beyond u128.
        let mut big = BigStore::new(None);
        big.low = u128::MAX;
        big.receive(5, false);
        assert_eq!(big.overflow, 1);
        assert_eq!(big.low, 4);
        let text = big.to_decimal();
        let mut back = BigStore::new(None);
        assert!(back.set_decimal(&text));
        assert_eq!((back.low, back.overflow), (4, 1));
        assert_eq!(big.extract(10, false), 10);
        assert_eq!(big.extract(i64::MAX, false), i64::MAX / 2);
    }

    /// T-VLT-19: every single offer across the edge is at most 2^31 - 1.
    #[test]
    fn t_vlt_19_edge_clamp() {
        assert_eq!(clamp_edge(2_140_000_000_000), i32::MAX);
        assert_eq!(clamp_edge(-5), 0);
        assert_eq!(clamp_edge(1000), 1000);
    }

    #[test]
    fn store_limits() {
        let mut s = Store::new(100, 30, 50);
        assert_eq!(s.receive(80, false), 30);
        assert_eq!(s.extract(80, false), 30);
        assert_eq!(s.stored, 0);
    }

    #[test]
    fn decimal_round_trip() {
        let mut s = BigStore::new(None);
        assert!(s.set_decimal("340282366920938463463374607431768211456")); // 2^128
        assert_eq!((s.low, s.overflow), (0, 1));
        assert_eq!(s.to_decimal(), "340282366920938463463374607431768211456");
        assert!(!s.set_decimal("12a"));
        assert_eq!(grouped("45500000"), "45,500,000");
    }
}
