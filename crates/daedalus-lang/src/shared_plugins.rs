//! Plugins shared by every Daedalus IDE (the `DaedalusPlugins` repo): the
//! ones this edition shows, read once per run. They are data only; nothing
//! from a plugin runs without a click (Run › a task types it into a
//! Terminal). Turning one off in the HUB applies on the next start.

use std::sync::OnceLock;

pub use daedalus_plugins::Plugin;
use daedalus_plugins::{Catalog, Settings};

use crate::language::Language;

struct Shared {
    catalog: Catalog,
    settings: Settings,
}

/// What one edition shows: indexes into `catalog.plugins`, and file
/// pattern → language from those plugins.
struct View {
    shown: Vec<usize>,
    files: Vec<(String, Language)>,
}

fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(|| {
        // Tests see only the built-in plugins, never the user's folder.
        if cfg!(test) {
            Shared {
                catalog: Catalog::builtin(),
                settings: Settings::default(),
            }
        } else {
            Shared {
                catalog: Catalog::load(),
                settings: Settings::load(),
            }
        }
    })
}

/// This edition's view (the language gate's edition, so unit tests that
/// switch editions see that edition's plugins).
fn view() -> &'static View {
    static BY_EDITION: [OnceLock<View>; 256] = [const { OnceLock::new() }; 256];
    BY_EDITION[crate::edition::language_edition_id() as usize].get_or_init(|| {
        let s = shared();
        let slug = crate::edition::language_edition().map(|e| e.slug);
        let shown: Vec<usize> = s
            .catalog
            .plugins
            .iter()
            .enumerate()
            .filter(|(_, p)| s.settings.is_enabled(&p.id))
            .filter(|(_, p)| slug.is_none_or(|e| s.catalog.shows_in(p, e)))
            .map(|(i, _)| i)
            .collect();
        let mut files = Vec::new();
        for &i in &shown {
            for (pat, lang) in &s.catalog.plugins[i].files {
                if let Some(l) = Language::every().find(|l| l.display_name() == lang) {
                    files.push((pat.clone(), l));
                }
            }
        }
        View { shown, files }
    })
}

/// The shared plugins this edition shows, in pack order.
pub fn visible() -> impl Iterator<Item = &'static Plugin> {
    let c = &shared().catalog;
    view().shown.iter().map(move |&i| &c.plugins[i])
}

/// How many [`visible`] plugins there are.
pub fn count() -> usize {
    view().shown.len()
}

/// The `n`th visible plugin.
pub fn get(n: usize) -> Option<&'static Plugin> {
    let c = &shared().catalog;
    view().shown.get(n).map(|&i| &c.plugins[i])
}

/// Icon letters and colour of the `n`th visible plugin.
pub fn icon(n: usize) -> Option<(String, [u8; 3])> {
    let p = get(n)?;
    Some((p.mark(), shared().catalog.color(p)))
}

/// Problems reading the user's plugin files.
pub fn errors() -> &'static [String] {
    &shared().catalog.errors
}

/// The language a shared plugin gives `file_name` (`Jenkinsfile` →
/// Groovy), whatever the edition; [`Language::from_path`] still gates it.
pub fn language_for(file_name: &str) -> Option<Language> {
    view()
        .files
        .iter()
        .find(|(pat, _)| daedalus_plugins::pattern_matches(pat, file_name))
        .map(|&(_, l)| l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_plugin_file_type_names_a_language() {
        let _all = crate::edition::all_languages();
        let c = Catalog::builtin();
        for p in &c.plugins {
            for (pat, lang) in &p.files {
                assert!(
                    Language::every().any(|l| l.display_name() == lang),
                    "{}: {pat} → unknown language {lang:?}",
                    p.id
                );
            }
        }
    }
}
