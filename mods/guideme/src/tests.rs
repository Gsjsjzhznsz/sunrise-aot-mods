//! Unit tests of the parts that need no game: front matter, Markdown, SNBT, links.
use crate::{book, md, snbt};

#[test]
fn front_matter_and_items() {
    let p = book::parse_page("---\nnavigation:\n  title: Drive\n  parent: index.md\n  position: 20\n  icon: drive\nitem_ids:\n- ae2:drive\ncategories: [devices, storage]\n---\n\n# ME Drive\n");
    assert_eq!(p.nav.title, "Drive");
    assert_eq!(p.nav.parent.as_deref(), Some("index.md"));
    assert_eq!(p.nav.position, 20);
    assert_eq!(p.items, vec!["ae2:drive"]);
    assert_eq!(p.categories, vec!["devices", "storage"]);
    assert!(p.body.starts_with("# ME Drive"));
}

#[test]
fn links_resolve_relative() {
    assert_eq!(book::resolve("items/drive.md", "../index.md"), "index.md");
    assert_eq!(book::resolve("items/drive.md", "cell.md#top"), "items/cell.md");
    assert_eq!(book::resolve("a/b.md", "/c.md"), "c.md");
}

#[test]
fn markdown_blocks() {
    let b = md::blocks("# T\n\nSome **bold** and [a link](x.md) and <ItemLink id=\"drive\" />.\n\n- one\n- two\n\n<RecipeFor id=\"drive\" />\n\n<GameScene zoom=\"3\">\n  <ImportStructure src=\"s.snbt\" />\n  <IsometricCamera yaw=\"90\" pitch=\"20\" />\n</GameScene>\n\n| a | b |\n|---|---|\n| 1 | 2 |\n", "ae2");
    assert!(matches!(b[0], md::Block::Heading(1, _)));
    let md::Block::Para(spans) = &b[1] else { panic!("{:?}", b[1]) };
    assert!(spans.iter().any(|s| s.bold && s.text == "bold"));
    assert!(spans.iter().any(|s| s.link == Some(md::Link::Page("x.md".into()))));
    assert!(spans.iter().any(|s| s.link == Some(md::Link::Item("ae2:drive".into()))));
    assert!(matches!(b[2], md::Block::Item(0, None, _)));
    assert!(matches!(&b[4], md::Block::RecipeFor(id) if id == "ae2:drive"));
    let md::Block::Scene(s) = &b[5] else { panic!("{:?}", b[5]) };
    assert_eq!(s.structures, vec!["s.snbt"]);
    assert_eq!((s.yaw, s.pitch), (90.0, 20.0));
    let md::Block::Table(rows) = &b[6] else { panic!("{:?}", b[6]) };
    assert_eq!(rows.len(), 2);
}

#[test]
fn snbt_structure() {
    let s = "{DataVersion:4325,size:[2,1,1],palette:[{Name:\"minecraft:stone\"},{Name:\"minecraft:oak_log\",Properties:{axis:\"y\"}},{Name:\"minecraft:air\"}],blocks:[{pos:[0,0,0],state:0},{pos:[1,0,0],state:1},{pos:[1,1,0],state:2}]}";
    let b = snbt::structure(s).unwrap();
    assert_eq!(b, vec![([0, 0, 0], "minecraft:stone".to_owned()), ([1, 0, 0], "minecraft:oak_log[axis=y]".to_owned())]);
}

#[test]
fn images_keep_their_src() {
    let b = md::blocks("![The melter](tconstruct:book/meltergui.png \"t\")\n\n<img src=\"pics/a.png\" alt=\"A\" />\n", "tconstruct");
    let imgs: Vec<(String, String)> = b.iter().filter_map(|x| if let md::Block::Image(a, s) = x { Some((a.clone(), s.clone())) } else { None }).collect();
    assert_eq!(imgs, vec![("The melter".to_owned(), "tconstruct:book/meltergui.png".to_owned()), ("A".to_owned(), "pics/a.png".to_owned())]);
}

#[test]
fn click_places_cut_to_the_clip() {
    use crate::view::cut;
    let page = [100.0, 20.0, 200.0, 100.0];
    // A line half scrolled off the top keeps its lower half.
    assert_eq!(cut([110.0, 15.0, 50.0, 10.0], page), Some([110.0, 20.0, 50.0, 5.0]));
    // Wholly above or below the page: gone.
    assert_eq!(cut([110.0, 0.0, 50.0, 10.0], page), None);
    assert_eq!(cut([110.0, 120.0, 50.0, 10.0], page), None);
    // Inside: unchanged.
    assert_eq!(cut([110.0, 30.0, 50.0, 10.0], page), Some([110.0, 30.0, 50.0, 10.0]));
}

#[test]
fn table_columns_follow_their_content() {
    use crate::view::column_widths;
    let sum = |w: &[f32]| w.iter().sum::<f32>();
    // Room to spare: each column keeps its width, the rest shared evenly.
    let w = column_widths(&[100.0, 20.0, 30.0], 210.0);
    assert!((w[0] - 120.0).abs() < 0.01 && (w[1] - 40.0).abs() < 0.01 && (w[2] - 50.0).abs() < 0.01);
    // Too wide: cut in proportion to the page, the long first column still widest.
    let w = column_widths(&[300.0, 20.0, 30.0, 30.0], 200.0);
    assert!((sum(&w) - 200.0).abs() < 0.01);
    assert!(w[0] > w[1] && w[0] > w[2]);
    // A short column keeps at least a third of an even share.
    assert!(w[1] >= 200.0 / 4.0 / 3.0 * 0.99);
}

/// A commands menu keeps only the pages of the player's level or less, in every language; a page whose parent went
/// moves to the top, and the start page falls back to one still there.
#[test]
fn commands_menu_is_cut_to_the_level() {
    let page = |level: u8, parent: Option<&str>| {
        let mut p = book::parse_page(&format!("---\nlevel: {level}\n---\n# x\n"));
        p.nav.parent = parent.map(str::to_owned);
        p
    };
    let mut g = book::Guide { ns: "testmod".into(), start: "index.md".into(), commands: true, ..Default::default() };
    g.pages.insert("index.md".into(), page(0, None));
    g.pages.insert("op.md".into(), page(4, Some("index.md")));
    g.pages.insert("gm.md".into(), page(2, Some("index.md")));
    g.pages.insert("under_op.md".into(), page(0, Some("op.md")));
    g.translations.entry("es_es".into()).or_default().insert("op.md".into(), page(4, Some("index.md")));
    assert_eq!(book::parse_page("---\nlevel: 9\n---\n").level, 4);
    *book::COMMAND_BOOKS.lock().unwrap() = vec![g];
    let everyone = book::commands_for("testmod", 0).unwrap();
    assert_eq!(everyone.pages.keys().cloned().collect::<Vec<_>>(), vec!["index.md", "under_op.md"]);
    assert_eq!(everyone.pages["under_op.md"].nav.parent, None);
    assert!(everyone.translations["es_es"].is_empty());
    let gm = book::commands_for("testmod", 2).unwrap();
    assert!(gm.pages.contains_key("gm.md") && !gm.pages.contains_key("op.md"));
    let owner = book::commands_for("testmod", 4).unwrap();
    assert_eq!(owner.pages.len(), 4);
    assert_eq!(owner.pages["under_op.md"].nav.parent.as_deref(), Some("op.md"));
    assert!(book::commands_for("other", 4).is_none());
}

#[test]
fn scene_annotations() {
    let b = md::blocks("<GameScene zoom=\"4\">\n  <ImportStructure src=\"s.snbt\" />\n  <BoxAnnotation color=\"#dddddd\" min=\"1.2 0.2 3.2\" max=\"1.8 0.8 3.8\" alwaysOnTop={true} thickness=\"0.05\">\n        More than 8 channels\n        are cut off.\n  </BoxAnnotation>\n  <LineAnnotation color=\"#80ff0000\" from=\"0 0 0\" to=\"1 1 1\" alwaysOnTop={true}/>\n  <DiamondAnnotation pos=\"2 0.5 2\" color=\"#00ff00\">Here</DiamondAnnotation>\n  <IsometricCamera yaw=\"90\" pitch=\"20\" />\n</GameScene>\n\nAfter.\n", "ae2");
    let md::Block::Scene(s) = &b[0] else { panic!("{:?}", b[0]) };
    assert_eq!(s.structures, vec!["s.snbt"]);
    assert_eq!((s.yaw, s.pitch), (90.0, 20.0));
    assert_eq!(s.annotations.len(), 3);
    let a = &s.annotations[0];
    assert_eq!(a.shape, md::Shape::Box([1.2, 0.2, 3.2], [1.8, 0.8, 3.8]));
    assert_eq!((a.color, a.thickness), (0xFFDD_DDDD, 0.05));
    assert_eq!(a.text, "More than 8 channels are cut off.");
    assert_eq!(s.annotations[1].shape, md::Shape::Line([0.0; 3], [1.0; 3]));
    assert_eq!(s.annotations[1].color, 0x80FF_0000);
    assert_eq!(s.annotations[1].text, "");
    assert_eq!(s.annotations[2].shape, md::Shape::Diamond([2.0, 0.5, 2.0]));
    assert_eq!(s.annotations[2].text, "Here");
    // The scene's text stays out of the page; the paragraph after it is kept.
    assert_eq!(b.len(), 2);
}

#[test]
fn scene_point_matches_sunrise() {
    use crate::view::scene_point;
    use mod_api::SceneView;
    let rect = [0.0, 0.0, 100.0, 100.0];
    let close = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
    // Unturned: seen from the north looking south, so east (+x) is on the left and up is up.
    let v = SceneView::new([0.0; 3], 0.0, 0.0, 10.0);
    assert!(close(scene_point(rect, v, [0.0; 3]), [50.0, 50.0]));
    assert!(close(scene_point(rect, v, [1.0, 0.0, 0.0]), [40.0, 50.0]));
    assert!(close(scene_point(rect, v, [0.0, 1.0, 0.0]), [50.0, 40.0]));
    // Turned 90 degrees counterclockwise seen from above: south (+z) comes to the left.
    let v = SceneView::new([0.0; 3], 90.0, 0.0, 10.0);
    assert!(close(scene_point(rect, v, [0.0, 0.0, 1.0]), [40.0, 50.0]));
    // Tilted: the top towards the viewer, so the far (south) side rises.
    let v = SceneView::new([0.0; 3], 0.0, 90.0, 10.0);
    assert!(close(scene_point(rect, v, [0.0, 0.0, 1.0]), [50.0, 40.0]));
}

#[test]
fn png_header_size() {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend(300u32.to_be_bytes());
    png.extend(120u32.to_be_bytes());
    assert_eq!(book::png_size(&png), Some([300, 120]));
    assert_eq!(book::png_size(b"not a png at all, no header"), None);
}

#[test]
fn autolink_first_mention() {
    let b = md::blocks("Put a Basic Battery near the Battery Charger, then another Basic Battery.\n\n# Basic Battery\n\n`Basic Battery`", "powah");
    let names = vec![("Battery Charger".to_owned(), "powah:charger".to_owned()), ("Basic Battery".to_owned(), "powah:battery".to_owned())];
    let b = md::autolink(b, &names, |id| id != "powah:charger");
    let md::Block::Para(s) = &b[0] else { panic!() };
    let links: Vec<_> = s.iter().filter_map(|s| s.link.clone().map(|l| (s.text.clone(), l))).collect();
    assert_eq!(links, vec![("Basic Battery".to_owned(), md::Link::Item("powah:battery".into()))]);
    assert_eq!(s.iter().map(|s| s.text.as_str()).collect::<String>(), "Put a Basic Battery near the Battery Charger, then another Basic Battery.");
    assert!(matches!(&b[1], md::Block::Heading(_, h) if h.iter().all(|s| s.link.is_none())));
}

fn entry(name: &str, ns: &str, id: &str) -> crate::home::Entry {
    crate::home::Entry { guide: 0, ns: ns.into(), id: id.into(), name: name.into(), icon: None, item: None }
}

#[test]
fn home_filter() {
    use crate::home::{filter, matches};
    let all = vec![entry("Applied Energistics 2", "ae2", "ae2"), entry("Iron Furnaces", "ironfurnaces", "ironfurnaces"), entry("Powah!", "powah", "powah")];
    assert_eq!(filter(&all, "").len(), 3);
    assert_eq!(filter(&all, "   ").len(), 3);
    assert!(matches(&all[1], "IRON"));
    assert!(matches(&all[1], "iron fur"));
    assert!(!matches(&all[1], "iron pow"));
    assert!(matches(&all[0], "ae2"), "by id");
    assert!(matches(&all[0], "energ"));
    assert!(filter(&all, "zzz").is_empty());
}

#[test]
fn home_grid_keys() {
    use crate::home::{columns, step};
    assert_eq!(columns(100.0, 76.0, 6.0), 1);
    assert_eq!(columns(464.0, 76.0, 6.0), 5);
    assert_eq!(step(0, 5, 7, "key.keyboard.down"), 5);
    assert_eq!(step(3, 5, 7, "key.keyboard.down"), 6, "onto the shorter last row");
    assert_eq!(step(6, 5, 7, "key.keyboard.down"), 6);
    assert_eq!(step(6, 5, 7, "key.keyboard.up"), 1);
    assert_eq!(step(0, 5, 7, "key.keyboard.left"), 0);
    assert_eq!(step(6, 5, 7, "key.keyboard.right"), 6);
    assert_eq!(step(9, 5, 7, "key.keyboard.home"), 0);
    assert_eq!(step(0, 5, 0, "key.keyboard.down"), 0);
}

#[test]
fn home_icon_resource() {
    use crate::home::icon_resource;
    assert_eq!(icon_resource("assets/ae2/icon.png").as_deref(), Some("ae2:icon.png"));
    assert_eq!(icon_resource("./assets/powah/textures/logo.png").as_deref(), Some("powah:textures/logo.png"));
    assert_eq!(icon_resource("icon.png"), None);
}

#[test]
fn inline_image_span() {
    let s = md::spans("has ![Plus](diagrams/plus.png) and [x](a.md)", "ae2");
    let pics: Vec<&str> = s.iter().filter_map(|x| x.text.strip_prefix('\u{2}')).collect();
    assert_eq!(pics, ["diagrams/plus.png\u{0}Plus"]);
    assert!(s.iter().all(|x| !x.text.contains('!')));
    assert!(s.iter().any(|x| x.text == "x" && x.link.is_some()));
}

#[test]
fn scene_pick_hull() {
    use crate::view::in_hull;
    let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [5.0, 5.0]];
    assert!(in_hull(&sq, [5.0, 2.0]));
    assert!(!in_hull(&sq, [11.0, 5.0]));
}

#[test]
fn search_plain_and_snippet() {
    use crate::search::{plain, snippet};
    let p = plain("# Title\n\nUse the <ItemLink id=\"drive\" /> with [a cell](cells.md) and **power**.");
    assert_eq!(p, "Title Use the with a cell and power .");
    let low = p.to_lowercase();
    assert!(snippet(&p, &low, "cell").contains("a cell"));
}

#[test]
fn scene_items_by_slot() {
    let Some(crate::snbt::Tag::Compound(c)) = crate::snbt::parse(r#"{Items: [{Slot: 2b, id: "ae2:silicon", count: 3}, {id: "minecraft:stone"}]}"#) else { panic!() };
    let items = crate::view::scene_items(&c);
    assert_eq!(items.len(), 3);
    assert_eq!(items[1], Some(("minecraft:stone".to_owned(), 1)));
    assert_eq!(items[2], Some(("ae2:silicon".to_owned(), 3)));
    assert_eq!(items[0], None);
}

#[test]
fn scene_animation_steps() {
    let page = "<GameScene>\n<Block x=\"0\" y=\"0\" z=\"0\" id=\"stone\" />\n<Animation period=\"40\">\n<At x=\"0\" y=\"1\" z=\"0\" ticks=\"10 20\" id=\"glass\" />\n<Lerp x=\"0\" y=\"0\" z=\"0\" ticks=\"0 20\" field=\"tank.amount\" from=\"0\" to=\"1000\" />\n<MovingItem item=\"diamond\" from=\"0 0 0\" to=\"2 0 0\" ticks=\"0 10\" />\n</Animation>\n</GameScene>";
    let blocks = crate::md::blocks(page, "minecraft");
    let Some(crate::md::Block::Scene(s)) = blocks.first() else { panic!("{blocks:?}") };
    assert_eq!(s.anim.period, 40);
    assert_eq!(s.anim.at(45), 5);
    let mut cells = s.blocks.clone();
    let mut ents = Vec::new();
    crate::view::animate(&mut cells, &mut ents, &s.anim, 5);
    assert_eq!(cells.len(), 1);
    crate::view::animate(&mut cells, &mut ents, &s.anim, 15);
    assert_eq!(cells[1], ([0, 1, 0], "minecraft:glass".to_owned()));
    let mut c = Vec::new();
    crate::view::lerp_fields(&mut c, &s.anim, [0, 0, 0], 10);
    let Some((_, crate::snbt::Tag::Compound(tank))) = c.first() else { panic!() };
    assert_eq!(tank[0].1, crate::snbt::Tag::Num(500.0));
    let fly = crate::view::moving_at(&s.anim, 5, 0.0);
    assert_eq!(fly, vec![("minecraft:diamond".to_owned(), [1.0, 0.0, 0.0])]);
    assert!(crate::view::moving_at(&s.anim, 12, 0.0).is_empty());
}

#[test]
fn keybind_playername_commandlink() {
    use crate::md::{spans, Link};
    let s = spans("Jump with <KeyBind id=\"key.jump\" />, <PlayerName/>: <CommandLink command=\"/time set day\">make it **day**</CommandLink>!", "ae2");
    assert!(s.iter().any(|s| s.text == "\u{3}key.jump" && s.code));
    assert!(s.iter().any(|s| s.text == "\u{3}@player"));
    let linked: Vec<_> = s.iter().filter(|s| s.link == Some(Link::Command("/time set day".to_owned()))).collect();
    assert_eq!(linked.len(), 2);
    assert!(linked[1].bold);
    assert_eq!(s.last().map(|s| s.text.as_str()), Some("!"));
}

#[test]
fn back_and_forward_through_search() {
    let mut v = crate::view::View::default();
    v.go(0, "a.md".into());
    v.go(0, "b.md".into());
    v.go_home();
    v.searching = true;
    v.squery = "drive".into();
    v.go(1, "c.md".into());
    v.back();
    assert!(v.home && v.searching && v.squery == "drive");
    v.back();
    assert!(!v.home && v.page == "b.md");
    v.forward();
    assert!(v.home && v.searching);
    v.forward();
    assert_eq!((v.guide, v.page.as_str()), (1, "c.md"));
    v.back();
    v.go(0, "d.md".into());
    assert!(v.ahead.is_empty());
}

#[test]
fn scene_entity_and_block_annotation() {
    let page = "<GameScene>\n<Block x=\"0\" y=\"0\" z=\"0\" id=\"grass_block\" />\n<Entity id=\"cow\" x=\"0.5\" y=\"1\" z=\"0.5\" rotationY=\"90\" />\n<BlockAnnotation pos=\"0 0 0\" color=\"#ff0000\">The grass</BlockAnnotation>\n</GameScene>";
    let blocks = crate::md::blocks(page, "minecraft");
    let Some(crate::md::Block::Scene(s)) = blocks.first() else { panic!("{blocks:?}") };
    assert_eq!(s.mobs, vec![("minecraft:cow".to_owned(), [0.5, 1.0, 0.5], 90.0, String::new())]);
    assert_eq!(s.annotations.len(), 1);
    assert_eq!(s.annotations[0].shape, crate::md::Shape::Box([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]));
    assert_eq!(s.annotations[0].text, "The grass");
}

#[test]
fn guide_item_ids_name_a_namespace() {
    assert_eq!(crate::item::guide_ns("ae2:guide"), "ae2");
    assert_eq!(crate::item::guide_ns("ae2"), "ae2");
    assert_eq!(crate::item::guide_ns(" powah:guide "), "powah");
}

#[test]
fn language_is_the_selected_locale_id() {
    use crate::view::{locale_from_code, pick_language};
    // The client's applied language wins, even over a lang file's own code (Ztones' zh_cn workaround).
    assert_eq!(pick_language(Some("zh_cn"), Some("en_us".into()), Some("zho-Hans_CN".into())), "zh_cn");
    assert_eq!(pick_language(Some("ja_JP"), None, None), "ja_jp");
    // Without a session: a lang file's guideme.lang_code, then 26.3's language.code tag mapped back.
    assert_eq!(pick_language(None, Some("de_de".into()), Some("deu_DE".into())), "de_de");
    assert_eq!(pick_language(None, None, Some("zho-Hans_CN".into())), "zh_cn");
    assert_eq!(pick_language(None, None, None), "en_us");
    assert_eq!(locale_from_code("zho-Hans_CN"), "zh_cn");
    assert_eq!(locale_from_code("zho-Hant_TW"), "zh_tw");
    assert_eq!(locale_from_code("jpn_JP"), "ja_jp");
    assert_eq!(locale_from_code("pt-BR"), "pt_br");
    assert_eq!(locale_from_code("ko_kr"), "ko_kr");
    assert_eq!(locale_from_code("es_419"), "es_419");
}
