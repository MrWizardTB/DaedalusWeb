# Daedalus Web

> Standalone Daedalus Web repo (edition `web`), split from daedalusIDEA.
> `cargo build` builds this edition by default; edition-specific code lives here.

# Working rules for daedalusIDEA

Low-token workflow — use the index before the source:
1. Read `docs/INDEX.md` first (crate map, hub types, deps, invariants, critical changes).
2. For structure questions use `graphify query|explain|path` on `graphify-out/graph.json`
   before grepping or opening files; then read only the exact files the task needs.
3. Summaries in short bullets; quiet/filtered command output (errors, failures only).
4. Plan + ask before multi-file or large edits; no unrequested refactors or docs.
5. After a critical change (new dependency, hub-type change, new effect/command, new
   crate link, milestone): add one row to "Critical changes" in `docs/INDEX.md`, update
   other sections only if they became wrong, then run `scripts/refresh-index`.

Standing rules: ask before adding a dependency not in INDEX's list; mark placeholder
data; after each milestone run build + tests and report what works and what is stubbed.
Build only via `scripts/cargo-safe`.
