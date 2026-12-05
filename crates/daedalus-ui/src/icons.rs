//! Icons. Most come from the Daedalus icon pack (`assets/icons`): the
//! `ui/` set is single-colour art in `currentColor`, rasterized white and
//! tinted at paint time; `pack/` holds the full-colour light/dark pairs
//! (every `lang-*` badge, code symbols, live view; table in `icons_pack.rs`,
//! made by `scripts/import-icon-pack.py`), and `languages/` keeps the older
//! badges the pack lacks (Gradle). A few shapes the pack lacks (logo,
//! chevrons, window controls) are drawn with the painter. Rasterized
//! textures are cached per size.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use daedalus_core::project::NodeKind;
use egui::{Color32, ColorImage, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    // ---- drawn with the painter
    Logo,
    Stop,
    ChevronRight,
    ChevronDown,
    More,
    Maximize,
    Minimize,
    // ---- full-colour pack pair (light/dark), ignores the tint
    LiveView,
    // ---- icon pack, ui/
    Plus,
    AiAssistant,
    Archive,
    Bookmark,
    Branch,
    Build,
    Check,
    Close,
    CodeReview,
    Commit,
    Copy,
    Config,
    Database,
    Bug,
    Delete,
    Diff,
    File,
    Folder,
    FolderOpen,
    Gradle,
    Ignored,
    Image,
    Intellisense,
    JavaFile,
    KotlinFile,
    LiveShare,
    Lock,
    Markdown,
    Minus,
    Notifications,
    Package,
    Plugin,
    Print,
    Profiler,
    PullRequest,
    Refresh,
    Rename,
    Play,
    Script,
    Search,
    Settings,
    SourceRoot,
    Structure,
    Terminal,
    TestFile,
    TestFolder,
    Toml,
    Tracked,
    Problems,
}

macro_rules! svg {
    ($p:literal) => {
        include_bytes!(concat!("../assets/icons/", $p)).as_slice()
    };
}

impl Icon {
    /// The pack's SVG for this icon, or `None` for a painter-drawn one.
    fn svg(self) -> Option<&'static [u8]> {
        Some(match self {
            Icon::Logo
            | Icon::Stop
            | Icon::ChevronRight
            | Icon::ChevronDown
            | Icon::More
            | Icon::Maximize
            | Icon::Minimize
            | Icon::LiveView => return None,
            Icon::Plus => svg!("ui/add.svg"),
            Icon::AiAssistant => svg!("ui/ai-assistant.svg"),
            Icon::Archive => svg!("ui/archive.svg"),
            Icon::Bookmark => svg!("ui/bookmark.svg"),
            Icon::Branch => svg!("ui/branch.svg"),
            Icon::Build => svg!("ui/build.svg"),
            Icon::Check => svg!("ui/check.svg"),
            Icon::Close => svg!("ui/close.svg"),
            Icon::CodeReview => svg!("ui/code-review.svg"),
            Icon::Commit => svg!("ui/commit.svg"),
            Icon::Copy => svg!("ui/copy.svg"),
            Icon::Config => svg!("ui/config.svg"),
            Icon::Database => svg!("ui/database.svg"),
            Icon::Bug => svg!("ui/debug.svg"),
            Icon::Delete => svg!("ui/delete.svg"),
            Icon::Diff => svg!("ui/diff.svg"),
            Icon::File => svg!("ui/file.svg"),
            Icon::Folder => svg!("ui/folder.svg"),
            Icon::FolderOpen => svg!("ui/folder-open.svg"),
            Icon::Gradle => svg!("ui/gradle.svg"),
            Icon::Ignored => svg!("ui/ignored.svg"),
            Icon::Image => svg!("ui/image.svg"),
            Icon::Intellisense => svg!("ui/intellisense.svg"),
            Icon::JavaFile => svg!("ui/java-file.svg"),
            Icon::KotlinFile => svg!("ui/kotlin-file.svg"),
            Icon::LiveShare => svg!("ui/live-share.svg"),
            Icon::Lock => svg!("ui/lock.svg"),
            Icon::Markdown => svg!("ui/markdown.svg"),
            Icon::Minus => svg!("ui/minus.svg"),
            Icon::Notifications => svg!("ui/notifications.svg"),
            Icon::Package => svg!("ui/package.svg"),
            Icon::Plugin => svg!("ui/plugin.svg"),
            Icon::Print => svg!("ui/print.svg"),
            Icon::Profiler => svg!("ui/profiler.svg"),
            Icon::PullRequest => svg!("ui/pull-request.svg"),
            Icon::Refresh => svg!("ui/refresh.svg"),
            Icon::Rename => svg!("ui/rename.svg"),
            Icon::Play => svg!("ui/run.svg"),
            Icon::Script => svg!("ui/script.svg"),
            Icon::Search => svg!("ui/search.svg"),
            Icon::Settings => svg!("ui/settings.svg"),
            Icon::SourceRoot => svg!("ui/source-root.svg"),
            Icon::Structure => svg!("ui/structure.svg"),
            Icon::Terminal => svg!("ui/terminal.svg"),
            Icon::TestFile => svg!("ui/test-file.svg"),
            Icon::TestFolder => svg!("ui/test-folder.svg"),
            Icon::Toml => svg!("ui/toml.svg"),
            Icon::Tracked => svg!("ui/tracked.svg"),
            Icon::Problems => svg!("ui/warning.svg"),
        })
    }
}

/// A language badge from the pack, by file stem (`"rust"`, `"python"`).
fn lang_svg(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "c" => svg!("languages/c.svg"),
        "cpp" => svg!("languages/cpp.svg"),
        "csharp" => svg!("languages/csharp.svg"),
        "css" => svg!("languages/css.svg"),
        "dart" => svg!("languages/dart.svg"),
        "elixir" => svg!("languages/elixir.svg"),
        "go" => svg!("languages/go.svg"),
        "gradle" => svg!("languages/gradle.svg"),
        "haskell" => svg!("languages/haskell.svg"),
        "html" => svg!("languages/html.svg"),
        "java" => svg!("languages/java.svg"),
        "javascript" => svg!("languages/javascript.svg"),
        "json" => svg!("languages/json.svg"),
        "kotlin" => svg!("languages/kotlin.svg"),
        "markdown" => svg!("languages/markdown.svg"),
        "php" => svg!("languages/php.svg"),
        "python" => svg!("languages/python.svg"),
        "ruby" => svg!("languages/ruby.svg"),
        "rust" => svg!("languages/rust.svg"),
        "scala" => svg!("languages/scala.svg"),
        "shell" => svg!("languages/shell.svg"),
        "sql" => svg!("languages/sql.svg"),
        "svelte" => svg!("languages/svelte.svg"),
        "swift" => svg!("languages/swift.svg"),
        "typescript" => svg!("languages/typescript.svg"),
        "vue" => svg!("languages/vue.svg"),
        _ => return None,
    })
}

/// Full-colour pack icons as (light, dark) pairs, by pack name (`class`,
/// `lang-rust`, `live-view`). A bare language name (`"rust"`, as plugin
/// badges use) also finds its `lang-` badge. Chosen by the theme at paint time.
fn themed_svg(name: &str) -> Option<(&'static [u8], &'static [u8])> {
    crate::icons_pack::pair(name).or_else(|| crate::icons_pack::pair(&["lang-", name].concat()))
}

/// A code symbol (Structure window, outline, completion).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    Class,
    Method,
    Field,
    Enum,
    Interface,
    Variable,
}

impl Symbol {
    fn name(self) -> &'static str {
        match self {
            Symbol::Class => "class",
            Symbol::Method => "method",
            Symbol::Field => "field",
            Symbol::Enum => "enum",
            Symbol::Interface => "interface",
            Symbol::Variable => "variable",
        }
    }
}

/// Paint a full-colour themed icon (light or dark variant by the palette).
fn paint_themed(painter: &Painter, rect: Rect, name: &'static str) -> bool {
    let Some((light, dark)) = themed_svg(name) else {
        return false;
    };
    let bytes = if crate::theme::current().dark {
        dark
    } else {
        light
    };
    paint_svg(painter, rect, name, bytes, Color32::WHITE);
    true
}

/// Paint a code symbol icon centred in `rect`.
pub fn paint_symbol(painter: &Painter, rect: Rect, symbol: Symbol) {
    paint_themed(painter, rect, symbol.name());
}

/// What to show before a name in the project tree or on an editor tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileIcon {
    /// Monochrome pack icon, tinted.
    Ui(Icon),
    /// Full-colour language badge (a `languages/` file stem).
    Lang(&'static str),
}

/// The language badge for a file name, by whole name or extension: a pack
/// name (`lang-rust`), or `gradle` for the older badge set.
pub fn language_of(file_name: &str) -> Option<&'static str> {
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".gradle.kts") {
        return Some("lang-gradle-kts");
    }
    if lower.ends_with(".gradle") {
        return Some("gradle");
    }
    if let Some(name) = by_whole_name(&lower) {
        return Some(name);
    }
    let ext = lower.rsplit_once('.').map_or("", |(_, e)| e);
    Some(match ext {
        "rs" => "lang-rust",
        "py" | "pyi" | "pyw" => "lang-python",
        "ipynb" => "lang-jupyter",
        "java" => "lang-java",
        "kt" | "kts" => "lang-kotlin",
        "js" | "mjs" | "cjs" => "lang-javascript",
        "jsx" => "lang-jsx",
        "ts" | "mts" | "cts" => "lang-typescript",
        "tsx" => "lang-tsx",
        "go" => "lang-go",
        "c" | "h" => "lang-c",
        "cpp" | "cc" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "ipp" | "inl" => "lang-cpp",
        // Project files take their language's badge, like Rider's tree.
        "cs" | "csx" | "sln" | "slnx" | "csproj" => "lang-csharp",
        "fs" | "fsi" | "fsx" | "fsproj" => "lang-fsharp",
        "vb" | "vbs" | "vbproj" => "lang-vb",
        "props" | "targets" | "nuspec" | "resx" | "xml" | "xsd" | "xsl" | "xslt" | "fxml"
        | "xaml" | "axaml" | "plist" | "config" => "lang-xml",
        "css" | "less" => "lang-css",
        "scss" | "sass" => "lang-sass",
        "styl" => "lang-stylus",
        "dart" => "lang-dart",
        "ex" | "exs" | "heex" => "lang-elixir",
        "erl" | "hrl" => "lang-erlang",
        "hs" | "lhs" => "lang-haskell",
        "html" | "htm" | "xhtml" => "lang-html",
        "json" => "lang-json",
        "jsonc" | "json5" => "lang-jsonc",
        "md" | "markdown" => "lang-markdown",
        "mdx" => "lang-mdx",
        "php" | "phtml" => "lang-php",
        "rb" | "rake" | "gemspec" | "erb" => "lang-ruby",
        "scala" | "sc" => "lang-scala",
        "sh" | "fish" => "lang-shell",
        "bash" => "lang-bash",
        "zsh" => "lang-zsh",
        "ps1" | "psm1" | "psd1" => "lang-powershell",
        "nu" => "lang-nushell",
        "sql" => "lang-sql",
        "svelte" => "lang-svelte",
        "swift" => "lang-swift",
        "vue" => "lang-vue",
        "astro" => "lang-astro",
        "lua" | "luau" => "lang-lua",
        "moon" => "lang-moonscript",
        "yaml" | "yml" => "lang-yaml",
        "toml" => "lang-toml",
        "zig" | "zon" => "lang-zig",
        "jl" => "lang-julia",
        "r" | "rmd" => "lang-r",
        "graphql" | "gql" => "lang-graphql",
        "tf" | "tfvars" => "lang-terraform",
        "hcl" => "lang-hcl",
        "nix" => "lang-nix",
        "proto" => "lang-proto",
        "prisma" => "lang-prisma",
        "sol" => "lang-solidity",
        "wasm" | "wat" => "lang-wasm",
        "wgsl" => "lang-wgsl",
        "glsl" | "vert" | "frag" | "geom" | "comp" => "lang-glsl",
        "mmd" | "mermaid" => "lang-mermaid",
        "tex" | "sty" | "cls" => "lang-latex",
        "typ" => "lang-typst",
        "m" | "mm" => "lang-objectivec",
        "ml" | "mli" => "lang-ocaml",
        "re" | "rei" => "lang-reason",
        "res" | "resi" => "lang-rescript",
        "clj" | "cljs" | "cljc" | "edn" => "lang-clojure",
        "lisp" | "cl" | "el" => "lang-lisp",
        "scm" | "ss" => "lang-scheme",
        "rkt" => "lang-racket",
        "pl" | "pm" => "lang-perl",
        "raku" | "rakumod" => "lang-raku",
        "nim" => "lang-nim",
        "cr" => "lang-crystal",
        "d" => "lang-d",
        "v" => "lang-verilog",
        "sv" | "svh" => "lang-systemverilog",
        "vhd" | "vhdl" => "lang-vhdl",
        "pas" | "pp" => "lang-pascal",
        "dpr" | "dfm" => "lang-delphi",
        "ada" | "adb" | "ads" => "lang-ada",
        "f" | "f90" | "f95" | "f03" | "f08" => "lang-fortran",
        "cob" | "cbl" => "lang-cobol",
        "asm" | "s" | "nasm" => "lang-assembly",
        "cu" | "cuh" => "lang-cuda",
        "gd" => "lang-gdscript",
        "groovy" | "gvy" => "lang-groovy",
        "hx" => "lang-haxe",
        "idr" => "lang-idris",
        "lean" => "lang-lean",
        "mojo" => "lang-mojo",
        "odin" => "lang-odin",
        "purs" => "lang-purescript",
        "roc" => "lang-roc",
        "tcl" => "lang-tcl",
        "vala" => "lang-vala",
        "awk" => "lang-awk",
        "bzl" | "bazel" => "lang-bazel",
        "bf" => "lang-brainfuck",
        "carbon" => "lang-carbon",
        "chpl" => "lang-chapel",
        "abap" => "lang-abap",
        "bas" => "lang-basic",
        "jq" => "lang-jq",
        "qml" => "lang-qml",
        "sml" => "lang-standardml",
        "wren" => "lang-wren",
        "gleam" => "lang-gleam",
        "cmake" => "lang-cmake",
        "mk" => "lang-makefile",
        "webmanifest" => "lang-webmanifest",
        "elm" => "lang-elm",
        "coffee" => "lang-coffeescript",
        "dockerfile" => "lang-docker",
        "env" => "lang-env",
        _ => return None,
    })
}

/// Badges picked by a well-known file name rather than its extension.
fn by_whole_name(lower: &str) -> Option<&'static str> {
    let stem = lower.split('.').next().unwrap_or("");
    Some(match lower {
        "dockerfile" | "containerfile" => "lang-docker",
        "makefile" | "gnumakefile" => "lang-makefile",
        "cmakelists.txt" => "lang-cmake",
        ".editorconfig" => "lang-editorconfig",
        ".gitignore" | ".gitattributes" | ".gitmodules" | ".dockerignore" | ".npmignore"
        | ".ignore" => "lang-gitignore",
        "pnpm-lock.yaml" | "pnpm-workspace.yaml" => "lang-pnpm",
        "bun.lockb" | "bun.lock" | "bunfig.toml" => "lang-bun",
        "deno.json" | "deno.jsonc" => "lang-deno",
        "build.bazel" | "workspace.bazel" | "module.bazel" => "lang-bazel",
        "manifest.json" | "site.webmanifest" => "lang-webmanifest",
        "openapi.yaml" | "openapi.yml" | "openapi.json" | "swagger.json" => "lang-openapi",
        _ if lower == ".env" || lower.starts_with(".env.") => "lang-env",
        _ if lower.starts_with(".prettierrc") || stem == "prettier" => "lang-prettier",
        _ if lower.starts_with(".eslintrc") || stem == "eslint" => "lang-eslint",
        _ if lower.starts_with("dockerfile.") || lower.ends_with(".dockerfile") => "lang-docker",
        "tailwind.config.js"
        | "tailwind.config.ts"
        | "tailwind.config.cjs"
        | "tailwind.config.mjs" => "lang-tailwind",
        "vite.config.js" | "vite.config.ts" | "vite.config.mjs" | "vite.config.mts" => "lang-vite",
        "next.config.js" | "next.config.ts" | "next.config.mjs" => "lang-nextjs",
        "nuxt.config.js" | "nuxt.config.ts" => "lang-nuxt",
        "angular.json" => "lang-angular",
        _ => return None,
    })
}

/// The icon for a file (by name) when it has no language badge.
fn file_kind_icon(file_name: &str) -> Icon {
    let lower = file_name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.').map_or("", |(_, e)| e);
    match (lower.as_str(), ext) {
        (".gitignore" | ".dockerignore" | ".ignore", _) => Icon::Ignored,
        (_, "toml") => Icon::Toml,
        (_, "lock") => Icon::Lock,
        (_, "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "ico" | "bmp") => Icon::Image,
        (_, "zip" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "7z" | "jar" | "war") => Icon::Archive,
        (_, "db" | "sqlite" | "sqlite3") => Icon::Database,
        (_, "ini" | "cfg" | "conf" | "properties" | "env") => Icon::Config,
        (".env" | ".editorconfig", _) => Icon::Config,
        _ => Icon::File,
    }
}

/// The icon for a project-tree node.
pub fn for_node(name: &str, kind: NodeKind, expanded: bool) -> FileIcon {
    match kind {
        NodeKind::File => for_file(name),
        NodeKind::Group => FileIcon::Ui(Icon::Package),
        NodeKind::Root | NodeKind::Dir => FileIcon::Ui(match name {
            "src" if kind == NodeKind::Dir => Icon::SourceRoot,
            "test" | "tests" | "__tests__" | "spec" if kind == NodeKind::Dir => Icon::TestFolder,
            _ if expanded => Icon::FolderOpen,
            _ => Icon::Folder,
        }),
    }
}

/// The icon for a file name (editor tabs, file nodes).
pub fn for_file(name: &str) -> FileIcon {
    match language_of(name) {
        Some(lang) => FileIcon::Lang(lang),
        None => FileIcon::Ui(file_kind_icon(name)),
    }
}

/// Paint a file icon centred in `rect`. `tint` colours monochrome icons;
/// language badges keep their own colours.
pub fn paint_file(painter: &Painter, rect: Rect, icon: FileIcon, tint: Color32) {
    match icon {
        FileIcon::Ui(i) => paint(painter, rect, i, tint),
        FileIcon::Lang(name) => {
            if !paint_themed(painter, rect, name)
                && let Some(bytes) = lang_svg(name)
            {
                paint_svg(painter, rect, name, bytes, Color32::WHITE);
            }
        }
    }
}

/// Paint a full-colour brand glyph (shared-plugin tiles) centred in `rect`.
pub fn paint_glyph(painter: &Painter, rect: Rect, svg: &'static [u8]) {
    paint_svg(painter, rect, "glyph", svg, Color32::WHITE);
}

/// Paint `icon` centred in `rect` (drawn at the rect's smaller side).
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    if let Some(bytes) = icon.svg() {
        paint_svg(painter, rect, icon, bytes, color);
        return;
    }
    if icon == Icon::LiveView {
        paint_themed(painter, rect, "live-view");
        return;
    }
    let size = rect.width().min(rect.height());
    let scale = size / 24.0;
    let c = Canvas {
        painter,
        origin: rect.center() - vec2(size, size) / 2.0,
        scale,
        stroke: Stroke::new((1.6 * scale).max(1.0), color),
        color,
    };
    match icon {
        Icon::Logo => {
            // v2 mark: a labyrinth D (brand/mark.svg, 1024 grid / 42.67).
            // One path: outer stem, outer bowl, back along the floor, the
            // inner stem and bowl; the dot is the labyrinth's centre.
            let arc = |pts: &mut Vec<(f32, f32)>, r: f32| {
                for i in 0..=16 {
                    let a = std::f32::consts::PI * (i as f32 / 16.0 - 0.5);
                    pts.push((12.0 + r * a.cos(), 12.0 + r * a.sin()));
                }
            };
            let mut pts = vec![(5.44, 18.56), (5.44, 5.44)];
            arc(&mut pts, 6.56);
            pts.extend([(8.63, 18.56), (8.63, 8.63)]);
            arc(&mut pts, 3.37);
            pts.push((10.83, 15.38));
            let centre = c.p(12.0, 12.0);
            Canvas {
                stroke: Stroke::new(1.5 * scale, color),
                ..c
            }
            .line(&pts);
            painter.circle_filled(centre, 0.95 * scale, color);
        }
        Icon::Stop => c.filled(&[(7.0, 7.0), (17.0, 7.0), (17.0, 17.0), (7.0, 17.0)]),
        Icon::ChevronRight => c.line(&[(10.0, 7.0), (15.0, 12.0), (10.0, 17.0)]),
        Icon::ChevronDown => c.line(&[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)]),
        Icon::More => {
            for x in [6.0, 12.0, 18.0] {
                painter.circle_filled(c.p(x, 12.0), 1.4 * scale, color);
            }
        }
        Icon::Maximize => c.rect(5.0, 5.0, 14.0, 14.0, 1.0),
        Icon::Minimize => c.line(&[(5.0, 12.0), (19.0, 12.0)]),
        _ => {}
    }
}

/// Small helper: allocate a square and paint an icon in it.
pub fn icon_rect(center: Pos2, size: f32) -> Rect {
    Rect::from_center_size(center, vec2(size, size))
}

// ---- SVG rasterization ----------------------------------------------------------

/// Rasterized textures by (SVG bytes address, pixel size). Every icon is a
/// distinct `'static` byte slice, so its address identifies it without
/// formatting a string key for each icon on every frame.
#[derive(Clone, Default)]
struct Cache(HashMap<(usize, u32), Option<TextureHandle>>);

fn paint_svg(
    painter: &Painter,
    rect: Rect,
    key: impl std::fmt::Debug,
    bytes: &'static [u8],
    tint: Color32,
) {
    let size = rect.width().min(rect.height());
    let ctx = painter.ctx();
    let px = (size * ctx.pixels_per_point()).round().clamp(1.0, 512.0) as u32;
    let key_name = || format!("{key:?}");
    let key = (bytes.as_ptr() as usize, px);
    let id = egui::Id::unique("daedalus_icon_cache");
    let cached = ctx.data(|d| d.get_temp::<Cache>(id).and_then(|c| c.0.get(&key).cloned()));
    let tex = match cached {
        Some(t) => t,
        None => {
            let tex = rasterize(bytes, px).map(|img| {
                ctx.load_texture(
                    format!("icon:{}@{px}", key_name()),
                    img,
                    egui::TextureOptions::LINEAR,
                )
            });
            ctx.data_mut(|d| {
                d.get_temp_mut_or_default::<Cache>(id)
                    .0
                    .insert(key, tex.clone())
            });
            tex
        }
    };
    if let Some(tex) = tex {
        let r = Rect::from_center_size(rect.center(), vec2(size, size));
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(tex.id(), r, uv, tint);
    }
}

/// Font database for the badges' text: only the bundled JetBrains Mono, so
/// rendering does not depend on what is installed.
fn fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    static DB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_font_data(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf").to_vec());
        db.set_monospace_family("JetBrains Mono");
        Arc::new(db)
    })
    .clone()
}

/// Render an SVG into a `px`×`px` image. `currentColor` becomes white so
/// the texture can be tinted.
pub fn rasterize(bytes: &[u8], px: u32) -> Option<ColorImage> {
    let text = std::str::from_utf8(bytes)
        .ok()?
        .replace("currentColor", "#FFFFFF");
    let opt = resvg::usvg::Options {
        font_family: "JetBrains Mono".into(),
        fontdb: fontdb(),
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_str(&text, &opt).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px)?;
    let s = tree.size();
    let scale = px as f32 / s.width().max(s.height());
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(ColorImage::from_rgba_premultiplied(
        [px as usize, px as usize],
        pixmap.data(),
    ))
}

// ---- painter-drawn shapes ---------------------------------------------------------

/// Maps the 24×24 SVG viewBox into `rect`.
struct Canvas<'a> {
    painter: &'a Painter,
    origin: Pos2,
    scale: f32,
    stroke: Stroke,
    color: Color32,
}

impl Canvas<'_> {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    fn line(&self, pts: &[(f32, f32)]) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.p(x, y)).collect();
        self.painter.add(Shape::line(pts, self.stroke));
    }

    fn filled(&self, pts: &[(f32, f32)]) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.p(x, y)).collect();
        self.painter.add(egui::epaint::PathShape::convex_polygon(
            pts,
            self.color,
            Stroke::NONE,
        ));
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32, radius: f32) {
        let r = Rect::from_min_max(self.p(x, y), self.p(x + w, y + h));
        self.painter.rect_stroke(
            r,
            radius * self.scale,
            self.stroke,
            egui::StrokeKind::Middle,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pack icon parses and leaves visible pixels.
    #[test]
    fn every_pack_svg_renders() {
        let ui = [
            Icon::Plus,
            Icon::AiAssistant,
            Icon::Archive,
            Icon::Bookmark,
            Icon::Branch,
            Icon::Build,
            Icon::Check,
            Icon::Close,
            Icon::CodeReview,
            Icon::Commit,
            Icon::Copy,
            Icon::Config,
            Icon::Database,
            Icon::Bug,
            Icon::Delete,
            Icon::Diff,
            Icon::File,
            Icon::Folder,
            Icon::FolderOpen,
            Icon::Gradle,
            Icon::Ignored,
            Icon::Image,
            Icon::Intellisense,
            Icon::JavaFile,
            Icon::KotlinFile,
            Icon::LiveShare,
            Icon::Lock,
            Icon::Markdown,
            Icon::Minus,
            Icon::Notifications,
            Icon::Package,
            Icon::Plugin,
            Icon::Print,
            Icon::Profiler,
            Icon::PullRequest,
            Icon::Refresh,
            Icon::Rename,
            Icon::Play,
            Icon::Script,
            Icon::Search,
            Icon::Settings,
            Icon::SourceRoot,
            Icon::Structure,
            Icon::Terminal,
            Icon::TestFile,
            Icon::TestFolder,
            Icon::Toml,
            Icon::Tracked,
            Icon::Problems,
        ];
        for icon in ui {
            let img = rasterize(icon.svg().unwrap(), 24).unwrap();
            assert!(img.pixels.iter().any(|p| p.a() > 0), "{icon:?} is blank");
        }
        for lang in [
            "c",
            "cpp",
            "csharp",
            "css",
            "dart",
            "elixir",
            "go",
            "gradle",
            "haskell",
            "html",
            "java",
            "javascript",
            "json",
            "kotlin",
            "markdown",
            "php",
            "python",
            "ruby",
            "rust",
            "scala",
            "svelte",
            "vue",
            "shell",
            "sql",
            "swift",
            "typescript",
        ] {
            let img = rasterize(lang_svg(lang).unwrap(), 40).unwrap();
            // The badge text is dark on the coloured tile: a dark pixel in
            // the middle row means the label rendered.
            let row = &img.pixels[20 * 40..21 * 40];
            assert!(
                row.iter().any(|p| p.r() < 80 && p.g() < 80 && p.a() > 200),
                "{lang} badge has no label"
            );
        }
    }

    /// Every themed pair renders in both variants, and every badge
    /// `language_of` can return has artwork.
    #[test]
    fn themed_icons_render() {
        // Every pack pair renders in both variants.
        for &name in crate::icons_pack::NAMES {
            let (light, dark) = themed_svg(name).unwrap();
            for bytes in [light, dark] {
                let img = rasterize(bytes, 16).unwrap();
                assert!(img.pixels.iter().any(|p| p.a() > 0), "{name} is blank");
            }
        }
        // Old plugin badges ("rust") still find their pack badge.
        assert!(themed_svg("rust").is_some());
        for file in [
            "a.lua",
            "a.yml",
            "a.xsd",
            "a.zig",
            "a.jl",
            "a.r",
            "a.rs",
            "a.vue",
            "a.csproj",
            "App.sln",
            ".editorconfig",
            "Dockerfile",
            ".env.local",
            "vite.config.ts",
            "build.gradle",
            "notes.ipynb",
        ] {
            let lang = language_of(file).unwrap();
            assert!(
                lang_svg(lang).is_some() || themed_svg(lang).is_some(),
                "{lang} has no badge"
            );
        }
    }

    /// Plugin glyphs render in their own colours (no white `currentColor`).
    #[test]
    fn plugin_glyphs_render() {
        for id in ["dotnet", "docker", "makefile", "make", "haskell"] {
            let Some(svg) = crate::plugin_glyphs::glyph(id) else {
                assert_eq!(id, "makefile", "{id} has no glyph");
                continue;
            };
            let img = rasterize(svg, 24).unwrap();
            assert!(
                img.pixels
                    .iter()
                    .any(|p| p.a() > 200 && (p.r() != p.g() || p.g() != p.b())),
                "{id} glyph has no colour"
            );
        }
    }

    #[test]
    fn file_icons_by_name() {
        assert_eq!(for_file("main.rs"), FileIcon::Lang("lang-rust"));
        assert_eq!(
            for_file("build.gradle.kts"),
            FileIcon::Lang("lang-gradle-kts")
        );
        assert_eq!(for_file("App.kt"), FileIcon::Lang("lang-kotlin"));
        assert_eq!(for_file("Program.cs"), FileIcon::Lang("lang-csharp"));
        assert_eq!(
            for_file("ConsoleApp2.csproj"),
            FileIcon::Lang("lang-csharp")
        );
        assert_eq!(
            for_file(".editorconfig"),
            FileIcon::Lang("lang-editorconfig")
        );
        assert_eq!(for_file("Cargo.toml"), FileIcon::Lang("lang-toml"));
        assert_eq!(for_file("Cargo.lock"), FileIcon::Ui(Icon::Lock));
        assert_eq!(for_file(".gitignore"), FileIcon::Lang("lang-gitignore"));
        assert_eq!(for_file("LICENSE"), FileIcon::Ui(Icon::File));
        assert_eq!(for_file("init.lua"), FileIcon::Lang("lang-lua"));
        assert_eq!(for_file("compose.yaml"), FileIcon::Lang("lang-yaml"));
        assert_eq!(for_file("pom.xml"), FileIcon::Lang("lang-xml"));
        assert_eq!(for_file("setup.cfg"), FileIcon::Ui(Icon::Config));
        assert_eq!(
            for_node("src", NodeKind::Dir, false),
            FileIcon::Ui(Icon::SourceRoot)
        );
        assert_eq!(
            for_node("docs", NodeKind::Dir, true),
            FileIcon::Ui(Icon::FolderOpen)
        );
    }
}
