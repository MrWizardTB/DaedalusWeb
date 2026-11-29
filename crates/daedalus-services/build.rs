//! Sets `cfg(edition_build)` when an edition feature is on, so tests of
//! the all-languages build can skip themselves.

fn main() {
    println!("cargo:rustc-check-cfg=cfg(edition_build)");
    if std::env::vars().any(|(k, _)| k.starts_with("CARGO_FEATURE_EDITION_")) {
        println!("cargo:rustc-cfg=edition_build");
    }
}
