//! Compile-time edition identity.
//!
//! Reads `packaging/editions.tsv` (the one table shared with the packaging
//! scripts) and writes `$OUT_DIR/edition_gen.rs` with:
//! - `EDITIONS`: every row, for listings and tests;
//! - the constants of the edition this build is for (`EDITION_ID`,
//!   `EDITION_SLUG`, `PRODUCT_NAME`, `APP_ID`, `ACCENT_HEX`, `ACCENT_RGB`,
//!   `DEFAULT_CONFIG_DIR`, `DEFAULT_DATA_DIR`, `DEFAULT_CACHE_DIR`,
//!   `LANGUAGES`, `TOOL_WINDOWS`).
//!
//! The edition is picked with one `edition-<slug>` Cargo feature. No feature
//! is the all-languages development build; two or more is a `compile_error!`.

use std::fmt::Write as _;
use std::path::PathBuf;

struct Row {
    id: u8,
    slug: String,
    product: String,
    app_id: String,
    accent: String,
    languages: Vec<String>,
    windows: Vec<String>,
    summary: String,
}

fn list(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from)
        .collect()
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let table = manifest.join("../../packaging/editions.tsv");
    println!("cargo:rerun-if-changed={}", table.display());
    let text =
        std::fs::read_to_string(&table).unwrap_or_else(|e| panic!("{}: {e}", table.display()));

    let mut rows = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        assert!(
            f.len() == 8,
            "editions.tsv line {}: want 8 tab-separated fields",
            n + 1
        );
        let accent = f[4].trim().to_string();
        assert!(
            accent.len() == 7
                && accent.starts_with('#')
                && u32::from_str_radix(&accent[1..], 16).is_ok(),
            "editions.tsv line {}: accent must be #RRGGBB",
            n + 1
        );
        rows.push(Row {
            id: f[0].trim().parse().expect("numeric id"),
            slug: f[1].trim().into(),
            product: f[2].trim().into(),
            app_id: f[3].trim().into(),
            accent,
            languages: list(f[5]),
            windows: list(f[6]),
            summary: f[7].trim().into(),
        });
    }

    // Enabled `edition-*` features, as slugs (`edition-cpp` -> `cpp`).
    let mut chosen: Vec<String> = std::env::vars()
        .filter_map(|(k, _)| {
            k.strip_prefix("CARGO_FEATURE_EDITION_")
                .map(|s| s.to_lowercase())
        })
        .collect();
    chosen.sort();

    // `cfg(edition_build)`: lets tests of all-languages behaviour skip.
    println!("cargo:rustc-check-cfg=cfg(edition_build)");
    if !chosen.is_empty() {
        println!("cargo:rustc-cfg=edition_build");
    }

    let mut out = String::new();
    out.push_str(
        "/// Every edition in `packaging/editions.tsv`.\npub const EDITIONS: &[EditionInfo] = &[\n",
    );
    for r in &rows {
        let _ = writeln!(
            out,
            "    EditionInfo {{ id: {}, slug: {:?}, product: {:?}, app_id: {:?}, accent_hex: {:?}, languages: &{:?}, tool_windows: &{:?}, summary: {:?} }},",
            r.id, r.slug, r.product, r.app_id, r.accent, r.languages, r.windows, r.summary
        );
    }
    out.push_str("];\n\n");

    if chosen.len() > 1 {
        let _ = writeln!(
            out,
            "compile_error!(\"enable at most one edition feature; got: {}\");",
            chosen.join(", ")
        );
        // Keep the rest of the crate compiling so only this error shows.
        chosen.truncate(1);
    }
    let row = chosen.first().map(|slug| {
        rows.iter()
            .find(|r| &r.slug == slug)
            .unwrap_or_else(|| panic!("feature edition-{slug} has no row in editions.tsv"))
    });
    // SQLite compiled into an edition that hides the Database window: only
    // binary size, so warn (dev builds keep daedalus-app's default features).
    if let Some(r) = row {
        let db = std::env::var_os("CARGO_FEATURE_DATABASE").is_some();
        if db && !r.windows.iter().any(|w| w == "database") {
            println!(
                "cargo:warning=edition-{} has no Database window but SQLite is compiled in; build with --no-default-features",
                r.slug
            );
        }
    }
    let (id, slug, product, app_id, accent, dir, langs, windows) = match row {
        Some(r) => (
            r.id,
            r.slug.as_str(),
            r.product.as_str(),
            r.app_id.as_str(),
            r.accent.as_str(),
            format!("daedalus-{}", r.slug),
            format!("{:?}", r.languages),
            format!("{:?}", r.windows),
        ),
        // All-languages build (development only).
        None => (
            0,
            "",
            "Daedalus",
            "dev.daedalus.IDEA",
            "#E0A458",
            "daedalus".to_string(),
            "[]".to_string(),
            "[\"gradle\", \"maven\", \"database\", \"website\"]".to_string(),
        ),
    };
    let _ = write!(
        out,
        "/// 0 = the all-languages build.\npub const EDITION_ID: u8 = {id};\n\
         /// Empty in the all-languages build.\npub const EDITION_SLUG: &str = {slug:?};\n\
         pub const PRODUCT_NAME: &str = {product:?};\n\
         /// Desktop app ID (Linux .desktop / Wayland app_id, macOS bundle id, Windows AUMID).\n\
         pub const APP_ID: &str = {app_id:?};\n\
         pub const ACCENT_HEX: &str = {accent:?};\n\
         pub const ACCENT_RGB: u32 = 0x{rgb};\n\
         /// Folder name under the OS config / data / cache directory.\n\
         pub const DEFAULT_CONFIG_DIR: &str = {dir:?};\n\
         pub const DEFAULT_DATA_DIR: &str = {dir:?};\n\
         pub const DEFAULT_CACHE_DIR: &str = {dir:?};\n\
         /// The folder name before the rename, moved on first start.\n\
         pub const LEGACY_DIR: &str = {legacy:?};\n\
         /// Language display names this edition offers; empty = all.\n\
         pub const LANGUAGES: &[&str] = &{langs};\n\
         /// Optional tool windows mounted in this edition.\n\
         pub const TOOL_WINDOWS: &[&str] = &{windows};\n",
        rgb = &accent[1..],
        legacy = if slug.is_empty() {
            "daedalusIDEA".to_owned()
        } else {
            format!("daedalusIDEA-{slug}")
        },
    );

    let dest = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("edition_gen.rs");
    std::fs::write(dest, out).unwrap();
}
