//! The guide's Markdown, with AE2's tags (`appeng.client.guidebook.compiler`): headings, paragraphs (bold, italic,
//! code, links, `<ItemLink>`), lists, quotes, code blocks, tables, rules, `<ItemImage>`, `<BlockImage>`, `<ItemIcon>`,
//! `<ItemGrid>`, `<Row>`/`<Column>`, `<RecipeFor>`, `<Recipe>`, `<GameScene>` with `<ImportStructure>`, `<Block>`
//! `<IsometricCamera>` and the scene annotations, `<SubPages>` and `<CategoryIndex>`. Unknown tags keep their text.

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Link {
    Page(String),
    Item(String),
    Web(String),
    /// `<CommandLink command="/x">`: clicking runs the command (as typed in chat).
    Command(String),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<Link>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Scene {
    pub structures: Vec<String>,
    pub blocks: Vec<([i32; 3], String)>,
    /// Block entities drawn with their blocks: (pos, block entity type, SNBT of its saved fields). A `<Block>`'s
    /// `entity="ns:type"` and `nbt='{...}'` (a faucet pouring: `{state:1,render_fluid:{FluidName:"ns:f",Amount:1}}`).
    /// A display, not a simulation: nothing ticks, so a faucet pours forever and the table below never fills.
    pub entities: Vec<([i32; 3], String, String)>,
    pub zoom: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// `<BoxAnnotation>`, `<LineAnnotation>` and `<DiamondAnnotation>`, in scene coordinates.
    pub annotations: Vec<Annotation>,
    /// `<Animation period="T">`: what changes over the scene's repeating ticks.
    pub anim: Animation,
    /// `<Entity id="minecraft:cow" x="1.5" y="1" z="1.5" rotationY="90" data="{...}"/>`: living entities standing in
    /// the scene (id, feet position, body yaw, saved fields as SNBT).
    pub mobs: Vec<(String, [f64; 3], f32, String)>,
}

/// A scene's animation, repeating every `period` ticks (20 a second); a period of 0 is a still scene.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Animation {
    pub period: u64,
    pub steps: Vec<Step>,
    pub moving: Vec<Moving>,
}

/// One change of an animation, for ticks `ticks.0 <= t < ticks.1` of each period.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    /// `<At x y z ticks="a b" id="state" entity="ns:type" nbt='{...}'/>`: the block (and its block entity) there for
    /// those ticks; `id="minecraft:air"` removes it.
    Set { pos: [i32; 3], ticks: (u64, u64), id: Option<String>, entity: Option<(String, String)> },
    /// `<Lerp x y z ticks="a b" field="tank.amount" from="0" to="4000"/>`: a number in the block entity's saved fields
    /// (a dotted path into its compounds) going from `from` to `to` over those ticks, then staying at `to` until the
    /// period ends.
    Lerp { pos: [i32; 3], ticks: (u64, u64), field: String, from: f64, to: f64 },
}

/// `<MovingItem item="ns:id" from="x y z" to="x y z" ticks="a b"/>`: an item flying in a straight line over those
/// ticks (fusion crafting's items flying to the core), drawn over the scene.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Moving {
    pub item: String,
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub ticks: (u64, u64),
}

impl Animation {
    /// The tick within the period at scene tick `tick` (0 for a still scene).
    pub fn at(&self, tick: u64) -> u64 {
        if self.period == 0 { 0 } else { tick % self.period }
    }
}

/// `ticks="a b"`: a tick range, `b` exclusive; one number is that single tick; none is the whole period.
fn ticks(tag: &str) -> (u64, u64) {
    let Some(v) = attr(tag, "ticks") else { return (0, u64::MAX) };
    let mut it = v.split([' ', ',']).filter(|s| !s.is_empty()).filter_map(|s| s.parse::<u64>().ok());
    match (it.next(), it.next()) {
        (Some(a), Some(b)) => (a, b.max(a + 1)),
        (Some(a), None) => (a, a + 1),
        _ => (0, u64::MAX),
    }
}

/// One animation child tag (its line), if it is one.
pub(crate) fn anim_step(l: &str, anim: &mut Animation) {
    let p = |k: &str| attr(l, k).and_then(|v| v.parse().ok()).unwrap_or(0);
    let pos = [p("x"), p("y"), p("z")];
    if l.starts_with("<Animation") {
        anim.period = attr(l, "period").and_then(|v| v.parse().ok()).unwrap_or(0);
    } else if l.starts_with("<At ") {
        let entity = attr(l, "entity").map(|e| (crate::book::item_id("minecraft", &e), attr(l, "nbt").unwrap_or_else(|| "{}".to_owned())));
        anim.steps.push(Step::Set { pos, ticks: ticks(l), id: attr(l, "id").map(|i| crate::book::item_id("minecraft", &i)), entity });
    } else if l.starts_with("<Lerp ") {
        let f = |k: &str| attr(l, k).and_then(|v| v.parse::<f64>().ok());
        if let (Some(field), Some(from), Some(to)) = (attr(l, "field"), f("from"), f("to")) {
            anim.steps.push(Step::Lerp { pos, ticks: ticks(l), field, from, to });
        }
    } else if l.starts_with("<MovingItem") {
        let v = |k: &str| attr(l, k).as_deref().and_then(vec3);
        if let (Some(item), Some(from), Some(to)) = (attr(l, "item"), v("from"), v("to")) {
            anim.moving.push(Moving { item: crate::book::item_id("minecraft", &item), from, to, ticks: ticks(l) });
        }
    }
}

/// A scene mark (GuideME's `InWorldAnnotation`): drawn over the scene, its text the tooltip under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Annotation {
    pub shape: Shape,
    /// ARGB.
    pub color: u32,
    /// Line width in blocks (GuideME's default 0.5 / 16).
    pub thickness: f32,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shape {
    Box([f32; 3], [f32; 3]),
    Line([f32; 3], [f32; 3]),
    Diamond([f32; 3]),
}

/// `"1.5 0 2"`: a point in the scene.
fn vec3(v: &str) -> Option<[f32; 3]> {
    let mut it = v.split([' ', ',']).filter(|s| !s.is_empty()).map(|s| s.parse::<f32>().ok());
    Some([it.next()??, it.next()??, it.next()??])
}

/// `#RRGGBB` or `#AARRGGBB` (GuideME's colour attribute); white otherwise.
pub(crate) fn color(v: Option<&str>) -> u32 {
    let Some(h) = v.and_then(|v| v.trim().strip_prefix('#')) else { return 0xFFFF_FFFF };
    match (h.len(), u32::from_str_radix(h, 16)) {
        (6, Ok(c)) => 0xFF00_0000 | c,
        (8, Ok(c)) => c,
        _ => 0xFFFF_FFFF,
    }
}

/// One annotation tag (its opening line).
pub(crate) fn annotation(tag: &str) -> Option<Annotation> {
    let name: String = tag.trim_start().trim_start_matches('<').chars().take_while(|c| c.is_alphanumeric()).collect();
    let v = |k: &str| attr(tag, k).as_deref().and_then(vec3);
    let shape = match name.as_str() {
        "BoxAnnotation" => Shape::Box(v("min")?, v("max")?),
        "LineAnnotation" => Shape::Line(v("from")?, v("to")?),
        "DiamondAnnotation" => Shape::Diamond(v("pos")?),
        // A whole block's outline: `pos="x y z"` (or x, y and z attributes).
        "BlockAnnotation" => {
            let p = v("pos").or_else(|| {
                let n = |k: &str| attr(tag, k).and_then(|s| s.parse::<f32>().ok());
                Some([n("x")?, n("y")?, n("z")?])
            })?;
            Shape::Box(p, [p[0] + 1.0, p[1] + 1.0, p[2] + 1.0])
        }
        _ => return None,
    };
    let thickness = attr(tag, "thickness").and_then(|t| t.parse().ok()).unwrap_or(0.5 / 16.0);
    Some(Annotation { shape, color: color(attr(tag, "color").as_deref()), thickness, text: String::new() })
}

#[derive(Clone, Debug)]
pub(crate) enum Block {
    Heading(u8, Vec<Span>),
    Para(Vec<Span>),
    /// A list item: its depth, its number (None: a bullet), its text.
    Item(usize, Option<u32>, Vec<Span>),
    Quote(Vec<Span>),
    Code(String),
    Rule,
    Table(Vec<Vec<Vec<Span>>>),
    /// Item pictures in a row: (item id, scale).
    Items(Vec<(String, f32)>),
    RecipeFor(String),
    Recipe(String),
    Scene(Scene),
    SubPages(Option<String>),
    CategoryIndex(String),
    /// A picture: its alt text and its `src` as written (`pic.png`, `../pic.png`, `/pic.png`, `ns:pic.png`).
    Image(String, String),
}

/// A tag's attribute: `name="v"`, `name={v}` or `name='v'`.
pub(crate) fn attr(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(i) = rest.find(name) {
        let before = rest[..i].chars().last();
        let after = &rest[i + name.len()..];
        if before.is_some_and(|c| c.is_whitespace()) && after.trim_start().starts_with('=') {
            let v = after.trim_start()[1..].trim_start();
            let (open, close) = match v.chars().next()? {
                '"' => ('"', '"'),
                '\'' => ('\'', '\''),
                '{' => ('{', '}'),
                _ => return v.split_whitespace().next().map(|s| s.trim_end_matches("/>").to_owned()),
            };
            let v = &v[open.len_utf8()..];
            return v.find(close).map(|end| v[..end].to_owned());
        }
        rest = &rest[i + name.len()..];
    }
    None
}

/// Inline Markdown: `**bold**`, `*italic*`/`_italic_`, `` `code` ``, `[text](link)`, `<ItemLink id="x"/>`,
/// `<br/>`; other tags are dropped, keeping their text.
pub(crate) fn spans(text: &str, ns: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let (mut bold, mut italic) = (false, false);
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<Span>, bold: bool, italic: bool| {
        if !cur.is_empty() {
            out.push(Span { text: std::mem::take(cur), bold, italic, ..Span::default() });
        }
    };
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let rest: String = chars[i..].iter().take(400).collect();
        if rest.starts_with("**") || rest.starts_with("__") {
            flush(&mut cur, &mut out, bold, italic);
            bold = !bold;
            i += 2;
        } else if c == '*'
            || (c == '_'
                && ((i == 0 || !chars[i - 1].is_alphanumeric()) && !italic
                    || italic && chars.get(i + 1).is_none_or(|n| !n.is_alphanumeric())))
        {
            flush(&mut cur, &mut out, bold, italic);
            italic = !italic;
            i += 1;
        } else if c == '`' {
            flush(&mut cur, &mut out, bold, italic);
            let end = chars[i + 1..].iter().position(|c| *c == '`').map(|e| i + 1 + e).unwrap_or(chars.len());
            out.push(Span { text: chars[i + 1..end].iter().collect(), code: true, bold, italic, ..Span::default() });
            i = end + 1;
        } else if c == '!'
            && rest.starts_with("![")
            && let Some(mid) = rest.find("](")
            && let Some(end) = rest[mid..].find(')')
        {
            // An inline picture: drawn at text height in the line (`\u{2}src\u{0}alt`).
            flush(&mut cur, &mut out, bold, italic);
            let alt = &rest[2..mid];
            let src = &rest[mid + 2..mid + end];
            out.push(Span { text: format!("\u{2}{src}\u{0}{alt}"), ..Span::default() });
            i += rest[..mid + end + 1].chars().count();
        } else if c == '['
            && let Some(mid) = rest.find("](")
            && let Some(end) = rest[mid..].find(')')
        {
            flush(&mut cur, &mut out, bold, italic);
            let label = &rest[1..mid];
            let target = &rest[mid + 2..mid + end];
            let link = if target.starts_with("http") { Link::Web(target.to_owned()) } else { Link::Page(target.to_owned()) };
            for s in spans(label, ns) {
                out.push(Span { link: Some(link.clone()), ..s });
            }
            i += rest[..mid + end + 1].chars().count();
        } else if c == '<'
            && rest.starts_with("<CommandLink")
            && let Some(open_end) = rest.find('>')
            && let Some(close) = rest.find("</CommandLink>")
            && close > open_end
        {
            // `<CommandLink command="/time set day" title="...">label</CommandLink>`: the label, linked to the command.
            flush(&mut cur, &mut out, bold, italic);
            let tag = &rest[..open_end + 1];
            let command = attr(tag, "command").unwrap_or_default();
            for s in spans(&rest[open_end + 1..close], ns) {
                out.push(Span { link: Some(Link::Command(command.clone())), ..s });
            }
            i += rest[..close + "</CommandLink>".len()].chars().count();
        } else if c == '<'
            && let Some(end) = rest.find('>')
        {
            flush(&mut cur, &mut out, bold, italic);
            let tag = &rest[..end + 1];
            if tag.starts_with("<ItemLink") {
                let id = crate::book::item_id(ns, &attr(tag, "id").unwrap_or_default());
                out.push(Span { text: format!("\u{1}{id}"), link: Some(Link::Item(id)), bold, italic, ..Span::default() });
            } else if tag.starts_with("<br") {
                out.push(Span { text: "\n".to_owned(), ..Span::default() });
            } else if tag.starts_with("<KeyBind") {
                // The key bound to a mapping (`<KeyBind id="key.jump" />`), named when drawn (`\u{3}` + mapping).
                out.push(Span { text: format!("\u{3}{}", attr(tag, "id").unwrap_or_default()), bold, italic, code: true, ..Span::default() });
            } else if tag.starts_with("<PlayerName") {
                out.push(Span { text: "\u{3}@player".to_owned(), bold, italic, ..Span::default() });
            }
            i += tag.chars().count();
        } else {
            cur.push(c);
            i += 1;
        }
    }
    flush(&mut cur, &mut out, bold, italic);
    out
}

/// The page's blocks.
pub(crate) fn blocks(body: &str, ns: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let lines: Vec<&str> = body.lines().collect();
    let mut i = 0;
    let mut para = String::new();
    let flush = |para: &mut String, out: &mut Vec<Block>| {
        if !para.trim().is_empty() {
            out.push(Block::Para(spans(para.trim(), ns)));
        }
        para.clear();
    };
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim();
        if t.is_empty() {
            flush(&mut para, &mut out);
            i += 1;
            continue;
        }
        if t.starts_with("```") {
            flush(&mut para, &mut out);
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            out.push(Block::Code(code.join("\n")));
            i += 1;
            continue;
        }
        if let Some(h) = t.strip_prefix('#') {
            flush(&mut para, &mut out);
            let level = 1 + h.chars().take_while(|c| *c == '#').count() as u8;
            out.push(Block::Heading(level, spans(h.trim_start_matches('#').trim(), ns)));
            i += 1;
            continue;
        }
        if t == "---" || t == "***" {
            flush(&mut para, &mut out);
            out.push(Block::Rule);
            i += 1;
            continue;
        }
        if let Some(q) = t.strip_prefix('>') {
            flush(&mut para, &mut out);
            out.push(Block::Quote(spans(q.trim(), ns)));
            i += 1;
            continue;
        }
        if t.starts_with('|') {
            flush(&mut para, &mut out);
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('|') {
                let row = lines[i].trim().trim_matches('|');
                if !row.chars().all(|c| "-:| ".contains(c)) {
                    rows.push(row.split('|').map(|c| spans(c.trim(), ns)).collect());
                }
                i += 1;
            }
            out.push(Block::Table(rows));
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let bullet = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("+ "));
        let numbered = t.split_once(". ").filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        if bullet.is_some() || numbered.is_some() {
            flush(&mut para, &mut out);
            let (n, text) = match numbered {
                Some((n, text)) => (n.parse().ok(), text),
                None => (None, bullet.unwrap_or("")),
            };
            // Lines that continue the item, indented under it.
            let mut text = text.to_owned();
            while i + 1 < lines.len() {
                let next = lines[i + 1];
                let nt = next.trim();
                let nindent = next.len() - next.trim_start().len();
                let numbered_next = nt.split_once(". ").is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
                if nt.is_empty() || nindent <= indent || nt.starts_with("- ") || nt.starts_with("* ") || nt.starts_with('<') || numbered_next {
                    break;
                }
                text.push(' ');
                text.push_str(nt);
                i += 1;
            }
            out.push(Block::Item(indent / 2, n, spans(&text, ns)));
            i += 1;
            continue;
        }
        if let Some(img) = t.strip_prefix("![") {
            flush(&mut para, &mut out);
            let (alt, rest) = img.split_once(']').unwrap_or((img, ""));
            // `(src "title")`: the src is the first word in the brackets.
            let src = rest.strip_prefix('(').and_then(|r| r.split(')').next()).and_then(|r| r.split_whitespace().next()).unwrap_or("");
            out.push(Block::Image(alt.to_owned(), src.to_owned()));
            i += 1;
            continue;
        }
        if t.starts_with('<')
            && !t.starts_with("<ItemLink")
            && !t.starts_with("<br")
            && !t.starts_with("<Color")
            && !t.starts_with("<a ")
            && !t.starts_with("<KeyBind")
            && !t.starts_with("<PlayerName")
            && !t.starts_with("<CommandLink")
        {
            flush(&mut para, &mut out);
            let name: String = t[1..].chars().take_while(|c| c.is_alphanumeric()).collect();
            match name.as_str() {
                "GameScene" => {
                    let mut s = Scene { zoom: attr(t, "zoom").and_then(|z| z.parse().ok()).unwrap_or(1.0), yaw: 225.0, pitch: 30.0, ..Scene::default() };
                    let mut j = i;
                    loop {
                        let l = lines[j].trim();
                        if l.starts_with("<ImportStructure") {
                            s.structures.push(attr(l, "src").unwrap_or_default());
                        } else if l.starts_with("<IsometricCamera") {
                            s.yaw = attr(l, "yaw").and_then(|v| v.parse().ok()).unwrap_or(s.yaw);
                            s.pitch = attr(l, "pitch").and_then(|v| v.parse().ok()).unwrap_or(s.pitch);
                        } else if let Some(open) = l.strip_prefix('<').filter(|r| r.contains("Annotation")).and(annotation(l)) {
                            // Its text runs to the closing tag (none when the tag closes itself).
                            let mut a = open;
                            let closing = |l: &str| {
                                l.contains("</BoxAnnotation") || l.contains("</LineAnnotation") || l.contains("</DiamondAnnotation") || l.contains("</BlockAnnotation")
                            };
                            let after = l.split_once('>').map(|(_, r)| r).unwrap_or("");
                            if !l.ends_with("/>") {
                                let mut text = vec![after.split("</").next().unwrap_or("").trim().to_owned()];
                                if !closing(l) {
                                    while j + 1 < lines.len() {
                                        j += 1;
                                        let t = lines[j].trim();
                                        text.push(t.split("</").next().unwrap_or("").trim().to_owned());
                                        if closing(t) {
                                            break;
                                        }
                                    }
                                }
                                a.text = text.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
                            }
                            s.annotations.push(a);
                            if j + 1 >= lines.len() {
                                break;
                            }
                            j += 1;
                            continue;
                        } else if l.starts_with("<Animation") || l.starts_with("<At ") || l.starts_with("<Lerp ") || l.starts_with("<MovingItem") {
                            anim_step(l, &mut s.anim);
                        } else if l.starts_with("<Entity ") {
                            let f = |k: &str| attr(l, k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
                            if let Some(id) = attr(l, "id") {
                                let yaw = attr(l, "rotationY").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                                s.mobs.push((crate::book::item_id("minecraft", &id), [f("x"), f("y"), f("z")], yaw, attr(l, "data").unwrap_or_default()));
                            }
                        } else if l.starts_with("<Block ") {
                            let p = |k: &str| attr(l, k).and_then(|v| v.parse().ok()).unwrap_or(0);
                            let pos = [p("x"), p("y"), p("z")];
                            s.blocks.push((pos, crate::book::item_id("minecraft", &attr(l, "id").unwrap_or_default())));
                            if let Some(e) = attr(l, "entity") {
                                s.entities.push((pos, crate::book::item_id("minecraft", &e), attr(l, "nbt").unwrap_or_else(|| "{}".to_owned())));
                            }
                        }
                        if l.contains("</GameScene>") || (j == i && l.ends_with("/>")) || j + 1 >= lines.len() {
                            break;
                        }
                        j += 1;
                    }
                    out.push(Block::Scene(s));
                    i = j + 1;
                    continue;
                }
                "ItemImage" | "BlockImage" | "ItemIcon" | "Row" | "Column" | "ItemGrid" => {
                    // A run of pictures (in a Row or alone) becomes one row.
                    let mut items = Vec::new();
                    let mut j = i;
                    let open_row = matches!(name.as_str(), "Row" | "Column" | "ItemGrid");
                    loop {
                        let l = lines[j].trim();
                        for part in l.split('<').skip(1) {
                            let tag = format!("<{part}");
                            if part.starts_with("ItemImage") || part.starts_with("BlockImage") || part.starts_with("ItemIcon") {
                                let scale = attr(&tag, "scale").and_then(|v| v.parse().ok()).unwrap_or(if part.starts_with("ItemIcon") { 1.0 } else { 2.0 });
                                items.push((crate::book::item_id(ns, &attr(&tag, "id").unwrap_or_default()), scale));
                            }
                        }
                        if !open_row || l.starts_with("</Row") || l.starts_with("</Column") || l.starts_with("</ItemGrid") || j + 1 >= lines.len() {
                            break;
                        }
                        j += 1;
                    }
                    if !items.is_empty() {
                        out.push(Block::Items(items));
                    }
                    i = j + 1;
                    continue;
                }
                // Java's floated picture (`align` left or right, text beside it): here a picture of its own.
                "FloatingImage" => out.push(Block::Image(attr(t, "title").or_else(|| attr(t, "alt")).unwrap_or_default(), attr(t, "src").unwrap_or_default())),
                "img" => out.push(Block::Image(attr(t, "alt").unwrap_or_default(), attr(t, "src").unwrap_or_default())),
                "RecipeFor" => out.push(Block::RecipeFor(crate::book::item_id(ns, &attr(t, "id").unwrap_or_default()))),
                "Recipe" => out.push(Block::Recipe(crate::book::item_id(ns, &attr(t, "id").unwrap_or_default()))),
                "SubPages" => out.push(Block::SubPages(attr(t, "id"))),
                "CategoryIndex" => out.push(Block::CategoryIndex(attr(t, "category").unwrap_or_default())),
                _ => {
                    // An unknown tag: its inner text, if any, as a paragraph.
                    let inner = t.split_once('>').map(|(_, r)| r).unwrap_or("");
                    let inner = inner.split("</").next().unwrap_or("");
                    if !inner.trim().is_empty() {
                        out.push(Block::Para(spans(inner, ns)));
                    }
                }
            }
            i += 1;
            continue;
        }
        if !para.is_empty() {
            para.push(' ');
        }
        para.push_str(t);
        // Two trailing spaces or a backslash break the line.
        if line.ends_with("  ") || line.ends_with('\\') {
            para.push_str("<br/>");
        }
        i += 1;
    }
    flush(&mut para, &mut out);
    out
}

/// Links the item names in a page's text to their pages, as AE2's guide writes `<ItemLink>` by hand: every guide
/// gets blue, clickable item mentions without marking them. `names` are (name, item id), longest first; `wanted`
/// says whether an id gets a link (it has a page, and not this one). Headings, code, links and tables stay as they
/// are; each item is linked once per page, at its first mention, like a wiki.
pub(crate) fn autolink(blocks: Vec<Block>, names: &[(String, String)], wanted: impl Fn(&str) -> bool) -> Vec<Block> {
    let mut done = std::collections::HashSet::new();
    let mut link = |spans: Vec<Span>| -> Vec<Span> {
        let mut out = Vec::new();
        for s in spans {
            if s.link.is_some() || s.code || s.text.starts_with('\u{1}') || s.text.starts_with('\u{2}') || s.text.starts_with('\u{3}') {
                if let Some(Link::Item(id)) = &s.link {
                    done.insert(id.clone());
                }
                out.push(s);
                continue;
            }
            let t = s.text.clone();
            let mut from = 0;
            let mut i = 0;
            while i < t.len() {
                let boundary = i == 0 || !t[..i].chars().next_back().is_some_and(char::is_alphanumeric);
                let hit = boundary
                    .then(|| {
                        names.iter().find(|(n, id)| {
                            t[i..].starts_with(n.as_str())
                                && !t[i + n.len()..].chars().next().is_some_and(char::is_alphanumeric)
                                && !done.contains(id)
                                && wanted(id)
                        })
                    })
                    .flatten();
                if let Some((n, id)) = hit {
                    if from < i {
                        out.push(Span { text: t[from..i].to_owned(), ..s.clone() });
                    }
                    out.push(Span { text: n.clone(), link: Some(Link::Item(id.clone())), ..s.clone() });
                    done.insert(id.clone());
                    i += n.len();
                    from = i;
                } else {
                    i += t[i..].chars().next().map_or(1, char::len_utf8);
                }
            }
            if from < t.len() {
                out.push(Span { text: t[from..].to_owned(), ..s });
            }
        }
        out
    };
    blocks
        .into_iter()
        .map(|b| match b {
            Block::Para(s) => Block::Para(link(s)),
            Block::Quote(s) => Block::Quote(link(s)),
            Block::Item(d, n, s) => Block::Item(d, n, link(s)),
            other => other,
        })
        .collect()
}
