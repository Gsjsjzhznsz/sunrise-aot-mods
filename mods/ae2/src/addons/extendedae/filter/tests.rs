use super::expr::glob;
use super::*;
use std::cell::Cell;

/// One fixed tag table for every test, since the memo is shared; counts its reads.
#[derive(Default)]
struct Fake {
    reads: Cell<usize>,
    unavailable: bool,
}

impl TagSource for Fake {
    fn item_tags(&self, item: &str) -> Option<Vec<String>> {
        self.reads.set(self.reads.get() + 1);
        let tags: &[&str] = match item {
            "minecraft:iron_ingot" => &["c:ingots", "c:ingots/iron"],
            "minecraft:gold_ingot" => &["c:ingots", "c:ingots/gold"],
            _ => &[],
        };
        (!self.unavailable).then(|| tags.iter().map(|t| (*t).to_owned()).collect())
    }

    fn fluid_in_tag(&self, fluid: &str, tag: &str) -> Option<bool> {
        self.reads.set(self.reads.get() + 1);
        (!self.unavailable).then(|| (fluid, tag) == ("minecraft:water", "c:water"))
    }
}

fn item(id: &str) -> AeKey {
    AeKey::item(id, "", 0, 0)
}

fn water() -> AeKey {
    AeKey::fluid("minecraft:water", "")
}

fn hits(expression: &str, tags: &[&str]) -> bool {
    let tags: Vec<String> = tags.iter().map(|t| (*t).to_owned()).collect();
    TagExpr::compile(expression).matches(&tags)
}

/// The expression over every assignment of the tags `a`, `b` and `c` equals `want`.
fn truth(expression: &str, want: fn(bool, bool, bool) -> bool) {
    for bits in 0..8 {
        let (a, b, c) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        let tags: Vec<&str> = [("a", a), ("b", b), ("c", c)].iter().filter(|(_, on)| *on).map(|(t, _)| *t).collect();
        assert_eq!(hits(expression, &tags), want(a, b, c), "{expression} over {tags:?}");
    }
}

#[test]
fn upstream_precedence_and_operators() {
    truth("a|b&c", |a, b, c| a || (b && c));
    truth("a&b|c", |a, b, c| (a && b) || c);
    truth("a|b^c", |a, b, c| a || (b != c));
    truth("a^b&c", |a, b, c| a != (b && c));
    truth("!a&b", |a, b, _| !a && b);
    truth("!!a", |a, _, _| a);
    truth("a^b", |a, b, _| a != b);
    truth("(a|b)&c", |a, b, c| (a || b) && c);
    truth("!(a|b)", |a, b, _| !(a || b));
    truth("((a))&(b^(c))", |a, b, c| a && (b != c));
}

#[test]
fn doubled_operators_and_whitespace_are_washed() {
    truth(" a && b || c ", |a, b, c| (a && b) || c);
    truth("a & & b", |a, b, _| a && b);
    assert!(hits("c : ingots", &["c:ingots"]));
}

#[test]
fn a_binary_operator_without_a_left_operand_is_skipped_as_upstream() {
    truth("&a", |a, _, _| a);
    truth("a|&b", |a, b, _| a || b);
    truth("(^a)", |a, _, _| a);
    truth("!&a", |a, _, _| !a);
}

#[test]
fn blank_and_invalid_expressions_match_nothing() {
    for expression in ["", "  ", "(a", "a)", "((a)", "(a))", "a&", "!", "&", "()", "!()", "a!b", "a(b)", "(a)b", "(a)!b", "a(b)&", ")a("] {
        assert!(!hits(expression, &["a", "b"]), "{expression:?}");
        assert!(!hits(expression, &[]), "{expression:?}");
    }
    assert!(TagExpr::compile(" \t ").is_blank());
    assert!(!TagExpr::compile("(a").is_blank());
}

#[test]
fn wildcards_match_any_run_and_the_rest_is_literal() {
    assert!(hits("c:ingots/*", &["c:ingots/iron"]));
    assert!(!hits("c:ingots/*", &["c:ingots"]));
    assert!(hits("*", &["minecraft:stone"]));
    assert!(!hits("*", &[]));
    assert!(glob("*:ingots/*", "c:ingots/gold"));
    assert!(glob("c:*", "c:"));
    assert!(glob("a*b*b", "abb"));
    assert!(!glob("a*b*b", "ab"));
    assert!(!glob("ab*ab", "ab"));
    assert!(!glob("c:ing.ts", "c:ingots"));
    assert!(!glob("c:ingots", "c:ingots/iron"));
}

#[test]
fn blank_lists_pass_everything_without_reading_tags() {
    let source = Fake::default();
    let list = TagList::new("", "  ");
    assert!(list.is_empty());
    assert!(list.listed_from(&source, &item("minecraft:cobblestone")));
    assert!(list.listed_from(&source, &water()));
    assert_eq!(source.reads.get(), 0);
}

#[test]
fn whitelist_and_blacklist_combine() {
    let source = Fake::default();
    let [iron, gold, stone] = ["minecraft:iron_ingot", "minecraft:gold_ingot", "minecraft:cobblestone"].map(item);
    let both = TagList::new("c:ingots", "c:ingots/gold");
    assert!(!both.is_empty());
    assert!(both.listed_from(&source, &iron));
    assert!(!both.listed_from(&source, &gold));
    assert!(!both.listed_from(&source, &stone));
    let black = TagList::new("", "c:ingots/gold");
    assert!(black.listed_from(&source, &iron));
    assert!(!black.listed_from(&source, &gold));
    assert!(black.listed_from(&source, &stone));
    let broken = TagList::new("(c:ingots", "");
    assert!(!broken.is_empty());
    assert!(!broken.listed_from(&source, &iron));
}

#[test]
fn an_item_id_counts_as_one_of_its_tags() {
    let list = TagList::new("minecraft:cobble*", "");
    assert!(list.listed_from(&Fake::default(), &item("minecraft:cobblestone")));
}

#[test]
fn fluids_match_literal_tags_and_ids_but_no_wildcard_tag() {
    let source = Fake::default();
    let listed = |white: &str, black: &str| TagList::new(white, black).listed_from(&source, &water());
    assert!(listed("c:water", ""));
    assert!(listed("minecraft:water", ""));
    assert!(listed("minecraft:wat*", ""));
    assert!(!listed("c:wat*", ""));
    assert!(!listed("c:lava", ""));
    assert!(listed("", "c:wat*"));
    assert!(!listed("", "c:water"));
    assert!(listed("!c:wat*&c:water", ""));
}

#[test]
fn answers_are_memoised_per_key_id_until_forgotten() {
    let source = Fake::default();
    let list = TagList::new("memo:only|c:ingots", "");
    let iron = item("minecraft:iron_ingot");
    assert!(list.listed_from(&source, &iron));
    assert!(list.listed_from(&source, &iron));
    assert!(TagList::new("memo:only | c:ingots", "").listed_from(&source, &AeKey::item("minecraft:iron_ingot", "[x=1]", 0, 0)));
    assert_eq!(source.reads.get(), 1);
    assert!(!list.listed_from(&source, &AeKey::fluid("minecraft:iron_ingot", "")));
    forget();
    let reads = source.reads.get();
    assert!(list.listed_from(&source, &iron));
    assert_eq!(source.reads.get(), reads + 1);
}

#[test]
fn unavailable_tags_list_nothing_and_are_not_memoised() {
    let down = Fake { unavailable: true, ..Fake::default() };
    let up = Fake::default();
    let list = TagList::new("", "unavailable:tag");
    for key in [item("minecraft:iron_ingot"), water()] {
        assert!(!list.listed_from(&down, &key));
        assert!(list.listed_from(&up, &key));
    }
}

#[test]
fn mod_list_splits_on_spaces_and_commas() {
    let list = ModList::new("minecraft, ae2");
    assert!(!list.is_empty());
    assert!(list.listed(&item("minecraft:stone")));
    assert!(list.listed(&item("ae2:certus_quartz_crystal")));
    assert!(list.listed(&water()));
    assert!(!list.listed(&item("extendedae:ex_interface")));
    assert!(ModList::new(" ,,minecraft  ae2,").listed(&item("ae2:fluix_crystal")));
    let blank = ModList::new(" , ");
    assert!(blank.is_empty());
    assert!(!blank.listed(&item("minecraft:stone")));
}
