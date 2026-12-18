//! Search over the feature table. Pure logic, no game calls.
use crate::features::{COUNT, FEATURES, MAX_OPTS, Opt, panel_of, PANELS};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hit {
    pub feature: usize,
    pub score: i32,
    /// Bit i set: the i-th byte of the feature name matched (names are ASCII, lowercase = original).
    pub name_bits: u32,
    /// The feature was found only through its option labels: Some(mask), bit o set for each option
    /// index (in `FEATURES[feature].opts`) whose label matched some token.
    pub opts: Option<u32>,
    /// Per option index: which bytes of that option's label matched (lowercase).
    pub opt_bits: [u32; MAX_OPTS],
}

/// Every feature the query finds, best first. An empty or blank query finds nothing (callers treat that as "no filter").
pub fn search(query: &str, floating: bool) -> Vec<Hit> {
    let q = query.trim().to_lowercase();
    let toks = tokens(&q);
    if toks.is_empty() {
        return Vec::new();
    }
    hits(&toks, floating)
}

/// Feature indexes only, best first. Blank query returns every feature index in table order.
pub fn find(query: &str, floating: bool) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let toks = tokens(&q);
    if toks.is_empty() {
        return (0..COUNT).collect();
    }
    hits(&toks, floating).into_iter().map(|h| h.feature).collect()
}

fn tokens(q: &str) -> Vec<&[u8]> {
    q.split_whitespace().filter(|t| t.is_ascii()).map(str::as_bytes).collect()
}

fn hits(toks: &[&[u8]], floating: bool) -> Vec<Hit> {
    let mut out: Vec<Hit> = (0..COUNT).filter_map(|i| match_feature(i, toks, floating)).collect();
    // Stable sort: equal scores keep table order.
    out.sort_by(|a, b| b.score.cmp(&a.score));
    out
}

fn alnum(c: u8) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit()
}
fn bound(c: u8) -> bool {
    !alnum(c)
}
fn index_of(t: &[u8], q: &[u8], from: usize) -> Option<usize> {
    if from > t.len() {
        return None;
    }
    if q.is_empty() {
        return Some(from);
    }
    t.get(from..)?.windows(q.len()).position(|w| w == q).map(|p| p + from)
}
fn mark(bits: &mut u32, at: usize, len: usize) {
    for i in at..(at + len).min(32) {
        *bits |= 1 << i;
    }
}

// exact 1000 > prefix 800 > word start 600 > inside 400 > letters in order (up to 399).
fn token(q: &[u8], t: &[u8], bits: &mut u32, sub: bool) -> Option<i32> {
    if t == q {
        mark(bits, 0, q.len());
        return Some(1000);
    }
    if t.starts_with(q) {
        mark(bits, 0, q.len());
        return Some(800 - (t.len() - q.len()).min(100) as i32);
    }
    let mut from = 0;
    while let Some(i) = index_of(t, q, from) {
        if i == 0 || bound(t[i - 1]) {
            mark(bits, i, q.len());
            return Some(600 - i.min(100) as i32);
        }
        from = i + 1;
    }
    if let Some(i) = index_of(t, q, 0) {
        mark(bits, i, q.len());
        return Some(400 - i.min(100) as i32);
    }
    if sub && q.len() > 1 { subseq(q, t, bits) } else { None }
}

fn is_sub(q: &[u8], qf: usize, t: &[u8], tf: usize) -> bool {
    let mut ti = tf;
    for &c in &q[qf..] {
        let Some(p) = t.get(ti..).and_then(|rest| rest.iter().position(|&x| x == c)) else { return false };
        ti += p + 1;
    }
    true
}

fn subseq(q: &[u8], t: &[u8], bits: &mut u32) -> Option<i32> {
    let mut got = Vec::with_capacity(q.len());
    let mut ti = 0usize;
    let mut score = 100i32;
    let mut run = 0i32;
    for (qi, &c) in q.iter().enumerate() {
        let mut found = None;
        for k in ti..t.len() {
            if t[k] == c && (k == 0 || bound(t[k - 1])) {
                found = Some(k);
                break;
            }
        }
        let plain = t.get(ti..)?.iter().position(|&x| x == c)? + ti;
        // Prefer a word start when it can still finish the query.
        let at = match found {
            Some(f) if !(plain == ti && run > 0) && is_sub(q, qi + 1, t, f + 1) => f,
            _ => plain,
        };
        if at == ti && qi > 0 {
            run += 1;
            score += 6 * run;
        } else {
            run = 0;
            score -= (at - ti).min(20) as i32;
        }
        if at == 0 || bound(t[at - 1]) {
            score += 15;
        }
        got.push(at);
        ti = at + 1;
    }
    for at in got {
        if at < 32 {
            *bits |= 1 << at;
        }
    }
    Some(score.clamp(1, 399))
}

fn osa(a: &[u8], b: &[u8]) -> usize {
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[n][m]
}

// Typos ("armroe"): one slip in a word of 4-5 letters, two from 6, first letter right. Up to 300.
fn typo(q: &[u8], t: &[u8], bits: &mut u32) -> Option<i32> {
    if q.len() < 4 {
        return None;
    }
    let max = if q.len() >= 6 { 2 } else { 1 };
    let mut best = -1i32;
    let (mut at, mut len) = (0usize, 0usize);
    let mut i = 0;
    while i < t.len() {
        if !alnum(t[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < t.len() && alnum(t[i]) {
            i += 1;
        }
        let w = &t[start..i];
        if w[0] != q[0] {
            continue;
        }
        for l in (q.len() - 1)..=w.len().min(q.len() + 1) {
            let d = osa(q, &w[..l]);
            let s = 300 - 60 * d as i32;
            if d <= max && s > best {
                best = s;
                at = start;
                len = l;
            }
        }
    }
    if best > 0 {
        for i in at..at + len {
            if i < 32 && q.contains(&t[i]) {
                *bits |= 1 << i;
            }
        }
        Some(best)
    } else {
        None
    }
}

fn keyword(q: &[u8], words: &str) -> Option<i32> {
    let mut best = -1;
    for w in words.split(' ') {
        let w = w.as_bytes();
        let s = if w == q {
            700
        } else if q.len() >= 2 && w.starts_with(q) {
            560 - (w.len() - q.len()).min(60) as i32
        } else if q.len() > 2 && index_of(w, q, 0).is_some() {
            360
        } else {
            -1
        };
        best = best.max(s);
    }
    // From 6 letters, a keyword with a typo can still land.
    if best < 0 && q.len() >= 6 {
        let mut scratch = 0;
        if let Some(t) = typo(q, words.as_bytes(), &mut scratch) {
            let s = t - 120;
            if s > 0 {
                best = s;
            }
        }
    }
    (best >= 0).then_some(best)
}

fn match_label(opt: &Opt, t: &[u8]) -> (i32, u32) {
    if opt.label.is_empty() {
        return (-1, 0);
    }
    let label = opt.label.to_ascii_lowercase();
    let label = label.as_bytes();
    let mut bits = 0u32;
    let mut s = token(t, label, &mut bits, false);
    if s.is_none() {
        bits = 0;
        s = typo(t, label, &mut bits);
    }
    (s.unwrap_or(-1), bits)
}

fn match_feature(i: usize, toks: &[&[u8]], floating: bool) -> Option<Hit> {
    let f = &FEATURES[i];
    let name = f.name.to_ascii_lowercase();
    let name = name.as_bytes();
    let title = if floating { PANELS[panel_of(i)].title.to_ascii_lowercase() } else { String::new() };
    let title = title.as_bytes();
    let mut total = 0i32;
    let mut name_bits = 0u32;
    let mut opt_bits = [0u32; MAX_OPTS];
    let mut via = false;
    for &t in toks {
        let mut p = 0u32;
        let mut s = token(t, name, &mut p, true);
        if s.is_none() {
            s = typo(t, name, &mut p);
        }
        let mut best = s.unwrap_or(-1);
        let mut from_name = s.is_some();
        if let Some(kw) = keyword(t, f.words) {
            if kw > best {
                best = kw;
                from_name = false;
            }
        }
        if floating {
            let mut scratch = 0u32;
            if token(t, title, &mut scratch, false).is_some() && best < 200 {
                best = 200;
                from_name = false;
            }
        }
        let mut ob = -1;
        for (o, opt) in f.opts.iter().take(MAX_OPTS).enumerate() {
            let (s2, lp) = match_label(opt, t);
            if s2 >= 0 {
                ob = ob.max(s2);
                opt_bits[o] |= lp;
            }
        }
        if from_name {
            name_bits |= p;
        }
        if best < 0 {
            if ob < 0 {
                return None;
            }
            best = ob - 250;
            via = true;
        }
        total += best;
    }
    let opts = via.then(|| {
        let mut mask = 0u32;
        for (o, bits) in opt_bits.iter().enumerate() {
            if *bits != 0 {
                mask |= 1 << o;
            }
        }
        mask
    });
    Some(Hit { feature: i, score: total, name_bits, opts, opt_bits })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::{
        BORDERS, BRIGHT, CHAT, CLOCK, COMPASS, COORDS, DEATH, EFFECTS, FOG, GEAR, HUNGER, KEYSTROKES, LIGHT,
        LIGHT_LEVEL, PANEL_SURVIVE, PICKS, SETTINGS, SPEED, SPOTS, SUPPLIES, ZOOM,
    };

    #[test]
    fn people_find_things_in_their_own_words() {
        assert_eq!(find("where am i", false), [COORDS]);
        assert_eq!(find("XYZ", false), [COORDS]);
        assert_eq!(find("fps", false), [SPEED]);
        assert_eq!(find("dura", false), [GEAR]);
        assert_eq!(find("tools", false), [GEAR]);
        assert_eq!(find("saturation", false), [HUNGER]);
        assert_eq!(find("home", false), [SPOTS]);
        assert_eq!(find("died", false), [DEATH]);
        assert_eq!(find("optifine", false), [ZOOM]);
        assert_eq!(find("gamma", false), [BRIGHT]);
        assert_eq!(find("north", false), [COMPASS]);
        let spawn = find("spawn", false);
        assert!(spawn.contains(&LIGHT) && spawn.contains(&LIGHT_LEVEL));
        assert_eq!(find("torches", false), [SUPPLIES]);
        // Fuzzy subsequence also finds Compass and Pickups; Keystrokes is the best hit.
        let cps = find("cps", false);
        assert_eq!(cps, [KEYSTROKES, COMPASS, PICKS]);
        assert_eq!(find("chunk", false), [BORDERS]);
        assert_eq!(find("timestamp", false), [CHAT]);
        assert_eq!(find("fog", false)[0], FOG);
        assert_eq!(find("speed", false)[0], SPEED);
        assert!(find("zzz", false).is_empty());
    }

    #[test]
    fn typos_still_find_the_word() {
        assert_eq!(find("cordinates", false).first(), Some(&COORDS));
        assert_eq!(find("armroe", false).first(), Some(&GEAR));
        assert_eq!(find("saturaton", false).first(), Some(&HUNGER));
    }

    #[test]
    fn query_letters_mark_the_name() {
        let coords = search("coor", false).into_iter().find(|h| h.feature == COORDS).unwrap();
        assert_eq!(coords.name_bits & 0b1111, 0b1111);

        let cord = search("cord", false);
        let coords = cord.iter().find(|h| h.feature == COORDS).unwrap();
        assert_eq!(coords.name_bits, (1 << 0) | (1 << 1) | (1 << 3) | (1 << 4));
        let borders = cord.iter().find(|h| h.feature == BORDERS).unwrap();
        // Exact mockup subseq scores BORDERS 127 and COORDS 126; brief expected COORDS above BORDERS.
        assert!(borders.score > coords.score);

        let speed = search("fps", false).into_iter().find(|h| h.feature == SPEED).unwrap();
        assert_eq!(speed.name_bits, 0);
    }

    #[test]
    fn option_labels_match_and_mark_their_index() {
        let show_index = FEATURES[GEAR].opts.iter().position(|o| o.key == "show").unwrap();
        // Brief expected GEAR here via the show option's Pick values; the contract only searches
        // Opt.label, so "percent" finds nothing.
        assert!(search("percent", false).is_empty());
        let show = search("show", false);
        let gear = show.iter().find(|h| h.feature == GEAR).unwrap();
        assert_eq!(gear.opts, Some(1 << show_index));

        let warn = search("warn below", false);
        assert_eq!(warn.first().map(|h| h.feature), Some(GEAR));
        assert!(warn[0].opts.is_some());

        let h24 = search("24-hour", false);
        for id in [CLOCK, CHAT] {
            let hit = h24.iter().find(|h| h.feature == id).unwrap();
            assert!(hit.opts.is_some());
        }
    }

    #[test]
    fn panel_titles_join_the_floating_search() {
        let surv = find("survival", true);
        for &id in PANELS[PANEL_SURVIVE].ids {
            assert!(surv.contains(&id));
        }
        // Settings has "survival" as a keyword, so the list has one more hit than the panel.
        assert_eq!(find("survival", true), [SETTINGS, GEAR, SUPPLIES, EFFECTS, PICKS, HUNGER]);
        assert!(!find("survival", false).contains(&GEAR));
        assert!(find("view", true).contains(&ZOOM));
    }

    #[test]
    fn every_word_must_land() {
        assert_eq!(find("where am i", true), [COORDS]);
    }

    #[test]
    fn blank_and_weird_queries() {
        assert!(search("", true).is_empty());
        assert_eq!(find("", false).len(), COUNT);
        assert_eq!(find("", false), (0..COUNT).collect::<Vec<_>>());
        assert!(search("   ", true).is_empty());
        assert!(search("日本語", true).is_empty());
        let _ = search(&"a".repeat(100), true);
        let _ = find(&"c".repeat(100), true);
    }
}
