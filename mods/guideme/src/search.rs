//! Full-text search over every guide's pages (GuideME's search screen): each page's title and text without its
//! Markdown and tags, matched case-insensitively on every word of the query, titles ranked first.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::book::Guide;

/// A page's words as plain text: tags, link targets, Markdown marks and front matter gone, spaces collapsed.
pub(crate) fn plain(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // A tag: dropped whole (its attributes are not text).
            '<' => {
                for d in chars.by_ref() {
                    if d == '>' {
                        break;
                    }
                }
                out.push(' ');
            }
            // `](target)`: the link text stays, the target goes.
            ']' if chars.peek() == Some(&'(') => {
                for d in chars.by_ref() {
                    if d == ')' {
                        break;
                    }
                }
            }
            '#' | '*' | '_' | '`' | '[' | '!' | '|' | '>' => out.push(' '),
            c if c.is_whitespace() => out.push(' '),
            c => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One result: the guide, its page, the page's title and a piece of text around the first match.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hit {
    pub guide: usize,
    pub page: String,
    pub title: String,
    pub snippet: String,
}

/// Plain text by (guide, page, language), lowercased alongside: worked out once per page, not each frame.
type Cache = HashMap<(usize, String, String), (String, String)>;
static TEXT: Mutex<Option<Cache>> = Mutex::new(None);

/// The pages matching every word of `query`, titles first, at most `limit`. `allowed` filters pages out (a page
/// whose mods are missing).
pub(crate) fn search(guides: &[Guide], lang: &str, query: &str, limit: usize, allowed: &dyn Fn(&Guide, &str) -> bool) -> Vec<Hit> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_owned).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut cache = TEXT.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    let mut scored: Vec<(u32, Hit)> = Vec::new();
    for (gi, g) in guides.iter().enumerate().filter(|(_, g)| !g.commands) {
        for path in g.pages.keys() {
            let Some(p) = g.page(path, lang) else { continue };
            if !allowed(g, path) {
                continue;
            }
            let (text, low) = cache
                .entry((gi, path.clone(), lang.to_owned()))
                .or_insert_with(|| {
                    let t = plain(&p.body);
                    let l = t.to_lowercase();
                    (t, l)
                })
                .clone();
            let title = p.nav.title.clone();
            let tl = title.to_lowercase();
            if !words.iter().all(|w| tl.contains(w.as_str()) || low.contains(w.as_str())) {
                continue;
            }
            let score = words.iter().filter(|w| tl.contains(w.as_str())).count() as u32 * 10 + u32::from(tl.starts_with(words[0].as_str())) * 5;
            scored.push((score, Hit { guide: gi, page: path.clone(), title, snippet: snippet(&text, &low, &words[0]) }));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    scored.into_iter().take(limit).map(|(_, h)| h).collect()
}

/// About 70 characters of `text` around the first place `word` is found (start of the text when only the title had it).
pub(crate) fn snippet(text: &str, low: &str, word: &str) -> String {
    let at = low.find(word).unwrap_or(0);
    // Byte offsets in `low` match `text` only for ASCII; count characters instead.
    let at_char = low[..at].chars().count();
    let start = at_char.saturating_sub(25);
    let piece: String = text.chars().skip(start).take(70).collect();
    let lead = if start > 0 { "…" } else { "" };
    let tail = if text.chars().count() > start + 70 { "…" } else { "" };
    format!("{lead}{}{tail}", piece.trim())
}
