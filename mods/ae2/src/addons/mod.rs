//! The in-fork AE2 addons: each a module in its own manifest namespace, reaching AE2 only through `crate::api`.

use mod_api::{Registrar, RegistrationContext};

mod advanced_ae;
mod appmek;
mod extendedae;
mod merequester;

type Register = fn(&mut dyn Registrar, &RegistrationContext);

/// Every addon module, by its id and namespace, and its register hook.
const ADDONS: &[(&str, Register)] = &[
    ("merequester", merequester::register),
    ("extendedae", extendedae::register),
    ("advanced_ae", advanced_ae::register),
    ("appmek", appmek::register),
];

/// The addons this release registers; each addon's ship commit adds its id.
pub const RELEASED: &[&str] = &["merequester", "extendedae", "advanced_ae"];

/// Called last in AE2's `register` hook; an addon not in `RELEASED` registers nothing.
pub(crate) fn register(r: &mut dyn Registrar, cx: &RegistrationContext) {
    for (id, register) in ADDONS {
        if RELEASED.contains(id) {
            register(r, cx);
        }
    }
}

pub(crate) fn forget_all() {
    merequester::forget_all();
    extendedae::forget_all();
    advanced_ae::forget_all();
}

/// Loaded tags changed (`/reload`): drops the addon caches that read them.
pub(crate) fn tags_reloaded() {
    extendedae::filter::forget();
}

pub(crate) fn client_forget() {
    merequester::client_forget();
    extendedae::client_forget();
    advanced_ae::client_forget();
}

pub(crate) fn player_logout(player: u128) {
    merequester::player_logout(player);
    extendedae::player_logout(player);
    advanced_ae::player_logout(player);
}

#[cfg(test)]
mod tests {
    use super::{ADDONS, RELEASED};
    use std::path::{Path, PathBuf};

    #[test]
    fn released_ids_are_addon_modules() {
        for (i, id) in RELEASED.iter().enumerate() {
            assert!(ADDONS.iter().any(|(a, _)| a == id), "{id} is in RELEASED but has no addon module");
            assert!(!RELEASED[..i].contains(id), "{id} is in RELEASED twice");
        }
    }

    #[test]
    fn addon_ids_are_manifest_namespaces() {
        let manifest = include_str!("../../sunrise-mod.toml");
        let line = manifest.lines().find(|l| l.starts_with("namespaces = ")).expect("sunrise-mod.toml namespaces");
        for (i, (id, _)) in ADDONS.iter().enumerate() {
            assert!(line.contains(&format!("\"{id}\"")), "{id} is not a namespace in sunrise-mod.toml");
            assert!(!ADDONS[..i].iter().any(|(a, _)| a == id), "{id} is in ADDONS twice");
        }
    }

    fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// The `crate::` paths in `source` that lead somewhere other than `crate::api` or `crate::addons`.
    fn internal_paths(source: &str) -> Vec<String> {
        let mut found = Vec::new();
        for (i, _) in source.match_indices("crate::") {
            let rest = &source[i + "crate::".len()..];
            let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
            let first = &rest[..end];
            if first != "api" && first != "addons" {
                found.push(format!("crate::{first}"));
            }
        }
        if source.contains("super::super") {
            found.push("super::super".into());
        }
        found
    }

    #[test]
    fn the_scan_finds_internal_paths() {
        assert_eq!(internal_paths("use crate::net::is_part;"), ["crate::net"]);
        assert_eq!(internal_paths("use crate::{api, core};"), ["crate::"]);
        assert_eq!(internal_paths("use super::super::bus;"), ["super::super"]);
        assert!(internal_paths("use crate::api::hosts; crate::addons::register;").is_empty());
    }

    #[test]
    fn addons_reach_ae2_only_through_api() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/addons");
        let mut files = Vec::new();
        rust_files(&dir, &mut files);
        assert!(!files.is_empty());
        for file in files.iter().filter(|f| !f.ends_with("src/addons/mod.rs")) {
            let found = internal_paths(&std::fs::read_to_string(file).unwrap());
            assert!(found.is_empty(), "{} reaches AE2 outside crate::api: {found:?}", file.display());
        }
    }
}
