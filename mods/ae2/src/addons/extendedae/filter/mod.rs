//! The tag and mod-id partition lists of ExtendedAE's tag and mod buses (`TagPriorityList`, `ModPriorityList`).

use crate::api::{AeKey, KeyType};
use mod_api::{FluidKey, Host, Identifier};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

mod expr;
#[cfg(test)]
mod tests;

pub(crate) use expr::TagExpr;

const MEMO_SIZE: usize = 16_384;

/// Washed whitelist, washed blacklist, key type, key id.
type MemoKey = (Arc<str>, Arc<str>, KeyType, Arc<str>);

static MEMO: LazyLock<Mutex<HashMap<MemoKey, bool>>> = LazyLock::new(Default::default);

fn memo() -> MutexGuard<'static, HashMap<MemoKey, bool>> {
    MEMO.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Drops the memoised answers, which depend on the loaded tags.
pub(crate) fn forget() {
    memo().clear();
}

/// The tag reads of a `TagList`; `None` while the game cannot answer.
trait TagSource {
    fn item_tags(&self, item: &str) -> Option<Vec<String>>;
    fn fluid_in_tag(&self, fluid: &str, tag: &str) -> Option<bool>;
}

struct HostTags<'a>(&'a dyn Host);

impl TagSource for HostTags<'_> {
    fn item_tags(&self, item: &str) -> Option<Vec<String>> {
        let key = self.0.item_key(&Identifier::parse(item).ok()?)?;
        Some(self.0.tags().item_tags(key)?.iter().map(ToString::to_string).collect())
    }

    fn fluid_in_tag(&self, fluid: &str, tag: &str) -> Option<bool> {
        // Upstream compares whole strings, so a token that is not a canonical id names no tag.
        let Some(name) = Identifier::parse(tag).ok().filter(|name| name.to_string() == tag) else { return Some(false) };
        let tags = self.0.tags();
        tags.fluid_in_tag(self.0.fluid_key(fluid)?, tags.key(&name)?.typed::<FluidKey>())
    }
}

/// `TagPriorityList(white, black)`.
pub(crate) struct TagList {
    white: TagExpr,
    black: TagExpr,
}

impl TagList {
    pub(crate) fn new(white: &str, black: &str) -> TagList {
        TagList { white: TagExpr::compile(white), black: TagExpr::compile(black) }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.white.is_blank() && self.black.is_blank()
    }

    pub(crate) fn listed(&self, host: &dyn Host, key: &AeKey) -> bool {
        self.listed_from(&HostTags(host), key)
    }

    fn listed_from(&self, source: &dyn TagSource, key: &AeKey) -> bool {
        if self.is_empty() {
            return true;
        }
        let primary = key.primary_key();
        let at = (self.white.text().clone(), self.black.text().clone(), primary.0, primary.1);
        if let Some(&listed) = memo().get(&at) {
            return listed;
        }
        let Some(listed) = self.resolve(source, key) else { return false };
        let mut memo = memo();
        if memo.len() >= MEMO_SIZE {
            memo.clear();
        }
        memo.insert(at, listed);
        listed
    }

    fn resolve(&self, source: &dyn TagSource, key: &AeKey) -> Option<bool> {
        let (white, black) = match key.key_type() {
            KeyType::Items => {
                let mut tags = source.item_tags(key.id())?;
                tags.push(key.id().to_owned());
                (self.white.matches(&tags), self.black.matches(&tags))
            }
            KeyType::Fluids => (fluid_matches(&self.white, source, key.id())?, fluid_matches(&self.black, source, key.id())?),
            _ => (false, false),
        };
        Some(if self.white.is_blank() { !black } else { white && !black })
    }
}

/// Fluid tags cannot be listed (eae3 F-11): a wildcard token only matches the fluid's id.
fn fluid_matches(expr: &TagExpr, source: &dyn TagSource, fluid: &str) -> Option<bool> {
    let mut known = true;
    let matched = expr.evaluate(|pattern| {
        if expr::glob(pattern, fluid) {
            return true;
        }
        if pattern.contains('*') {
            return false;
        }
        let tagged = source.fluid_in_tag(fluid, pattern);
        known &= tagged.is_some();
        tagged == Some(true)
    });
    known.then_some(matched)
}

/// `ModPriorityList`: mod ids split on spaces and commas.
pub(crate) struct ModList(HashSet<String>);

impl ModList {
    pub(crate) fn new(src: &str) -> ModList {
        ModList(src.split(|c: char| c == ',' || c.is_whitespace()).filter(|id| !id.is_empty()).map(str::to_owned).collect())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn listed(&self, key: &AeKey) -> bool {
        self.0.contains(key.mod_id())
    }
}
