//! World time as the clock and chat show it. No game calls.
/// `time` is the world's time of day in ticks: 0 at sunrise, 24000 a day.
pub fn clock(time: i64, h24: bool) -> String {
    let minutes = (time + 6000).rem_euclid(24000) * 60 / 1000;
    let (h, m) = (minutes / 60, minutes % 60);
    if h24 { format!("{h}:{m:02}") } else { format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" }) }
}

#[cfg(test)]
mod tests {
    use super::clock;
    #[test]
    fn clock_reads_the_world_time() {
        assert_eq!(clock(0, false), "6:00 am");
        assert_eq!(clock(0, true), "6:00");
        assert_eq!(clock(6000, true), "12:00");
        assert_eq!(clock(18000, false), "12:00 am");
        assert_eq!(clock(23150 + 24000 * 13, false), "5:09 am");
    }
}
