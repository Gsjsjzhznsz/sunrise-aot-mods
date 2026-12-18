//! Waypoints, and the death the player has already dealt with: one small file per world or server. No game calls.
use std::{fmt::Write, fs, io, path::Path, path::PathBuf};

pub const MAX_NAME: usize = 24;
pub const MAX_SPOTS: usize = 200;

/// A block in a dimension.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct At {
    pub pos: [i32; 3],
    pub dimension: String,
}
impl At {
    /// Metres from `eye`, when it is in the same dimension.
    pub fn distance(&self, eye: [f64; 3], dimension: &str) -> Option<f64> {
        (self.dimension == dimension).then(|| {
            let d = |k: usize| f64::from(self.pos[k]) + 0.5 - eye[k];
            (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
        })
    }
}
#[derive(Clone, PartialEq, Debug)]
pub struct Spot {
    /// Only for this session, so an animation stays with its spot.
    pub id: usize,
    pub name: String,
    pub ink: u8,
    pub at: At,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Book {
    pub spots: Vec<Spot>,
    /// The last death the player reached or dismissed.
    pub settled: Option<At>,
}

pub fn dimension_name(id: &str) -> String {
    match id {
        "minecraft:overworld" => "Overworld".into(),
        "minecraft:the_nether" => "Nether".into(),
        "minecraft:the_end" => "End".into(),
        _ => crate::app::plain(id),
    }
}
/// Names become one line of at most `MAX_NAME` characters.
pub fn tidy(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect::<String>().trim().to_owned()
}

impl Book {
    fn next_id(&self) -> usize {
        self.spots.iter().map(|s| s.id + 1).max().unwrap_or(0)
    }
    /// A name nobody has to think about: the biome, with a number when there is one already.
    pub fn name_for(&self, biome: Option<&str>) -> String {
        let base = tidy(biome.unwrap_or("Spot"));
        let taken = |n: &str| self.spots.iter().any(|s| s.name == n);
        if !taken(&base) {
            return base;
        }
        let short: String = base.chars().take(MAX_NAME - 4).collect();
        (2..).map(|n| format!("{} {n}", short.trim_end())).find(|n| !taken(n)).unwrap_or(base)
    }
    pub fn near(&self, at: &At) -> Option<&Spot> {
        self.spots.iter().find(|s| s.at.dimension == at.dimension && (0..3).all(|k| (s.at.pos[k] - at.pos[k]).abs() <= 2))
    }
    /// Adds a spot in the next colour. White is left for the text around it.
    pub fn add(&mut self, at: At, biome: Option<&str>, inks: usize) -> Option<&Spot> {
        if self.spots.len() >= MAX_SPOTS {
            return None;
        }
        let ink = self.spots.last().map_or(1, |s| (usize::from(s.ink) % (inks - 1) + 1) as u8);
        self.spots.push(Spot { id: self.next_id(), name: self.name_for(biome), ink, at });
        self.spots.last()
    }
    pub fn write(&self) -> String {
        let mut out = String::from("# Daybreak waypoints: color, x, y, z, dimension, name\n");
        for Spot { name, ink, at: At { pos: [x, y, z], dimension }, .. } in &self.spots {
            let _ = writeln!(out, "spot={ink} {x} {y} {z} {dimension} {name}");
        }
        if let Some(At { pos: [x, y, z], dimension }) = &self.settled {
            let _ = writeln!(out, "settled={x} {y} {z} {dimension}");
        }
        out
    }
    /// Skips lines it cannot read, so one bad line never costs the rest.
    pub fn read(text: &str, inks: usize) -> Self {
        fn at(words: &mut std::str::SplitN<'_, char>) -> Option<At> {
            let mut n = || words.next()?.parse().ok();
            let pos = [n()?, n()?, n()?];
            Some(At { pos, dimension: words.next().filter(|d| d.contains(':'))?.trim().to_owned() })
        }
        let mut book = Self::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match key {
                "spot" if book.spots.len() < MAX_SPOTS => {
                    let mut words = value.splitn(6, ' ');
                    let Some(ink) = words.next().and_then(|i| i.parse::<u8>().ok()).filter(|i| usize::from(*i) < inks) else { continue };
                    let Some(at) = at(&mut words) else { continue };
                    let name = tidy(words.next().unwrap_or(""));
                    if !name.is_empty() {
                        book.spots.push(Spot { id: book.next_id(), name, ink, at });
                    }
                }
                "settled" => book.settled = at(&mut value.splitn(4, ' ')),
                _ => {}
            }
        }
        book
    }
}

/// Each world and server has its own file: a readable name, and a hash so two of them never share one.
pub fn file(dir: &Path, world: &str) -> PathBuf {
    let slug: String = world.chars().take(40).map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c.to_ascii_lowercase() } else { '_' }).collect();
    dir.join(format!("{slug}-{:08x}.txt", crate::motion::id(world) as u32))
}
/// `play.example.net` and `Play.Example.net:25565` are the same server.
pub fn server_id(address: &str) -> String {
    let address = address.trim().to_lowercase();
    format!("server {}", address.strip_suffix(":25565").unwrap_or(&address))
}
/// Whole numbers out of text such as `-19444 -42 -10739`, `X: -19444, Y: -42, Z: -10739` or `/tp -19444 64 -10739`.
/// Fractions are rounded down, the way the game counts blocks.
pub fn numbers(text: &str) -> Vec<i32> {
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < chars.len() {
        let sign = matches!(chars[i], '-' | '+') && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit() || *d == '.');
        if chars[i].is_ascii_digit() || sign {
            let start = i;
            i += usize::from(sign);
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if let Ok(v) = word.parse::<f64>()
                && v.is_finite()
            {
                out.push(v.floor().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32);
            }
        } else {
            i += 1;
        }
    }
    out
}
/// What is in the file, even when some of it is damaged. A file that is there but says nothing readable is kept
/// aside, so saving never destroys it.
pub fn read_any(path: &Path) -> String {
    let Ok(bytes) = fs::read(path) else { return String::new() };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if !bytes.is_empty() && !text.starts_with('#') {
        let _ = fs::copy(path, path.with_extension("old"));
    }
    text
}
/// Writes beside the file first, so a crash never leaves half of it.
pub fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("part");
    fs::write(&part, text)?;
    fs::rename(part, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(x: i32, dimension: &str) -> At {
        At { pos: [x, 64, -3], dimension: dimension.into() }
    }
    #[test]
    fn what_is_saved_comes_back() {
        let mut book = Book::default();
        book.add(at(1, "minecraft:overworld"), Some("Cherry Grove"), 6);
        book.add(at(90, "minecraft:the_nether"), None, 6);
        book.spots[1].name = "Fort = \"big\" one".into();
        book.settled = Some(at(-5, "minecraft:the_end"));
        assert_eq!(Book::read(&book.write(), 6), book);
    }
    #[test]
    fn one_bad_line_costs_only_itself() {
        let text = "spot=9 1 2 3 minecraft:overworld Too bright\nspot=1 1 2 x minecraft:overworld No\nspot=1 1 2 3\nspot=2 1 2 3 minecraft:overworld  Good  \nsettled=1 2\nspot=1 1 2 3 minecraft:overworld \n";
        let book = Book::read(text, 6);
        assert_eq!((book.spots.len(), book.spots[0].name.as_str(), book.settled), (1, "Good", None));
    }
    #[test]
    fn names_come_from_the_biome_and_stay_apart() {
        let mut book = Book::default();
        for i in 0..3 {
            book.add(at(i * 100, "minecraft:overworld"), Some("Cherry Grove"), 6);
        }
        assert_eq!(book.spots.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Cherry Grove", "Cherry Grove 2", "Cherry Grove 3"]);
        assert_eq!(book.spots.iter().map(|s| s.ink).collect::<Vec<_>>(), [1, 2, 3]);
        assert!(book.name_for(Some(&"x".repeat(60))).chars().count() <= MAX_NAME);
    }
    #[test]
    fn colours_go_round_without_white() {
        let mut book = Book::default();
        (0..12).for_each(|i| _ = book.add(at(i * 9, "a:b"), None, 6));
        assert!(book.spots.iter().all(|s| (1..6).contains(&s.ink)));
        assert_eq!(book.spots[5].ink, 1);
    }
    #[test]
    fn servers_and_worlds_never_share_a_file() {
        let dir = Path::new("d");
        assert_eq!(server_id("Play.Example.net:25565"), server_id("play.example.net"));
        assert_ne!(file(dir, &server_id("a.net")), file(dir, "world a.net"));
        assert_ne!(file(dir, "world a/b"), file(dir, "world a_b"));
        let name = file(dir, "world ../../../etc");
        assert_eq!(name.parent(), Some(dir));
    }
    #[test]
    fn numbers_come_out_of_however_people_copy_coordinates() {
        assert_eq!(numbers("-19444 -42 -10739"), [-19444, -42, -10739]);
        assert_eq!(numbers("X: -19444, Y: -42, Z: -10739"), [-19444, -42, -10739]);
        assert_eq!(numbers("(-19444, -42, -10739)"), [-19444, -42, -10739]);
        assert_eq!(numbers("/tp Steve -19444 64 -10739 -90 20"), [-19444, 64, -10739, -90, 20]);
        assert_eq!(numbers("XYZ: -19444.5 / -42.0 / -10739.9"), [-19445, -42, -10740]);
        assert_eq!(numbers("  +7   8  "), [7, 8]);
        assert_eq!(numbers("Home"), [] as [i32; 0]);
        assert_eq!(numbers("- . -19444"), [-19444]);
    }
    #[test]
    fn a_damaged_file_keeps_what_can_be_read() {
        let dir = std::env::temp_dir().join(format!("daybreak-spots-{}", std::process::id()));
        let path = dir.join("w.txt");
        assert_eq!(read_any(&path), "");
        write_whole(&path, "# ok\nspot=1 1 2 3 a:b Home\n").unwrap();
        let mut bytes = fs::read(&path).unwrap();
        bytes.extend(b"spot=1 9 9 9 a:b Bad\xff\n");
        fs::write(&path, &bytes).unwrap();
        assert_eq!(Book::read(&read_any(&path), 6).spots.len(), 2);
        assert!(!path.with_extension("old").exists());
        fs::write(&path, b"\0\0\0").unwrap();
        assert!(Book::read(&read_any(&path), 6).spots.is_empty());
        assert!(path.with_extension("old").exists());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn distance_is_only_within_a_dimension() {
        let here = [1.5, 64.5, -2.5];
        assert_eq!(at(11, "a:b").distance(here, "a:b"), Some(10.));
        assert_eq!(at(11, "a:b").distance(here, "a:c"), None);
    }
}