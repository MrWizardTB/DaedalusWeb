#!/usr/bin/env bash
# Shared by package-linux and package-macos: version, paths, edition, cargo runner.
# EDITION=<slug> (a row of packaging/editions.tsv) packages that edition;
# unset = the all-languages daedalus build.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# Single source of truth: [workspace.package] version in Cargo.toml.
VERSION="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' "$ROOT/Cargo.toml")"
DIST="$ROOT/dist"
mkdir -p "$DIST"

EDITION="${EDITION:-web}"
if [[ -n "$EDITION" ]]; then
    row="$(awk -F'\t' -v s="$EDITION" '!/^#/ && $2 == s { print $2 "|" $3 "|" $4 "|" $5 "|" $8 }' \
        "$ROOT/packaging/editions.tsv")"
    [[ -n "$row" ]] || { echo "unknown EDITION '$EDITION' (see packaging/editions.tsv)" >&2; exit 1; }
    IFS='|' read -r SLUG PRODUCT APP_ID ACCENT SUMMARY <<<"$row"
    APP="daedalus-$SLUG"        # file names
    BIN="daedalus-$SLUG"            # installed command
    PKG="daedalus-$SLUG"        # .deb package name
    FEATURES=(--no-default-features --features "edition-$SLUG")
else
    SLUG=""
    PRODUCT=Daedalus
    APP_ID=dev.daedalus.IDEA
    ACCENT="#E0A458"
    SUMMARY="An IDE for every language, with nothing to download"
    APP=daedalus
    BIN=daedalus
    PKG=daedalus
    FEATURES=()
fi
export SLUG PRODUCT APP_ID ACCENT SUMMARY APP BIN PKG VERSION

# Build the dist profile (local builds go through cargo-safe's memory cap; CI
# has plain cargo), then copy the binary to the edition's name.
# Usage: cargo_build [--target TRIPLE]
cargo_build() {
    if [[ -z "${CI:-}" && -x "$ROOT/scripts/cargo-safe" ]]; then
        "$ROOT/scripts/cargo-safe" build --profile dist -p daedalus-app ${FEATURES[@]+"${FEATURES[@]}"} "$@"
    else
        cargo build --profile dist -p daedalus-app ${FEATURES[@]+"${FEATURES[@]}"} "$@"
    fi
    local dir="$ROOT/target"
    [[ "${1:-}" == --target ]] && dir="$dir/$2"
    if [[ "$BIN" != daedalus ]]; then
        cp "$dir/dist/daedalus" "$dir/dist/$BIN"
        # Bundled language server, named after the edition's binary.
        cp "$dir/dist/daedalus-ls" "$dir/dist/$BIN-ls"
    fi
}

# Fill @NAME@ @APP_ID@ @BIN@ @VERSION@ @SUMMARY@ @SLUG@ in a template (stdin -> stdout).
# Values pass through the environment, so "&", "#" or "/" in names are safe.
# XML=1 escapes them for plists.
render() {
    perl -pe '
        my %v = (NAME => $ENV{PRODUCT}, APP_ID => $ENV{APP_ID}, BIN => $ENV{BIN},
                 VERSION => $ENV{VERSION}, SUMMARY => $ENV{SUMMARY}, SLUG => $ENV{SLUG});
        if ($ENV{XML}) { for (values %v) { s/&/&amp;/g; s/</&lt;/g; s/>/&gt;/g } }
        s/\@(NAME|APP_ID|BIN|VERSION|SUMMARY|SLUG)\@/$v{$1}/g;
    '
}

# Icon set for this edition (daedalus.svg, daedalus-<n>.png, daedalus.ico).
# The repo's own edition uses its committed v2 brand icons (packaging/icons,
# see brand/); another edition gets the generic logo in its accent, written
# under $1, or the committed set when Pillow is missing. Prints the folder.
icon_dir() {
    if [[ -z "$SLUG" || "$SLUG" == "$(cat "$ROOT/packaging/icons/EDITION" 2>/dev/null)" ]]; then
        echo "$ROOT/packaging/icons"; return
    fi
    if python3 -I "$ROOT/scripts/make-icons.py" "$ACCENT" "$1/icons" "$SLUG" >/dev/null 2>&1; then
        echo "$1/icons"
    else
        echo "warning: Pillow missing; $PRODUCT uses the default icon" >&2
        echo "$ROOT/packaging/icons"
    fi
}
