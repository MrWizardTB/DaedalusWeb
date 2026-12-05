//! Rust starters (the Rust edition): workspaces, web, desktop, games, Wasm.

use super::Starter;

pub static STARTERS: &[Starter] = &[
    Starter {
        title: "Cargo Workspace",
        subtitle: "Rust · binary + library crates",
        language: "Rust",
        build: "Cargo",
        default_name: "rust-workspace",
        files: &[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\n\n[workspace.package]\nversion = \"0.1.0\"\nedition = \"2021\"\n",
            ),
            (
                "crates/{{kebab}}-core/Cargo.toml",
                "[package]\nname = \"{{kebab}}-core\"\nversion.workspace = true\nedition.workspace = true\n\n[dependencies]\n",
            ),
            (
                "crates/{{kebab}}-core/src/lib.rs",
                "//! Core logic, shared by the binaries.\n\n/// A greeting for `name`.\npub fn greeting(name: &str) -> String {\n    format!(\"Hello, {name}!\")\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn greets_by_name() {\n        assert_eq!(super::greeting(\"Ada\"), \"Hello, Ada!\");\n    }\n}\n",
            ),
            (
                "crates/{{kebab}}/Cargo.toml",
                "[package]\nname = \"{{kebab}}\"\nversion.workspace = true\nedition.workspace = true\n\n[dependencies]\n{{kebab}}-core = { path = \"../{{kebab}}-core\" }\n",
            ),
            (
                "crates/{{kebab}}/src/main.rs",
                "fn main() {\n    println!(\"{}\", {{snake}}_core::greeting(\"{{name}}\"));\n}\n",
            ),
        ],
        tests: &[],
        run: Some("cargo run -p {{kebab}}"),
        test_run: None,
        gitignore: "/target\n",
        main: "crates/{{kebab}}/src/main.rs",
    },
    Starter {
        title: "Actix Web Service",
        subtitle: "Rust · actix-web 4",
        language: "Rust",
        build: "Cargo",
        default_name: "actix-service",
        files: &[
            (
                "Cargo.toml",
                "[package]\nname = \"{{kebab}}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nactix-web = \"4\"\n",
            ),
            (
                "src/main.rs",
                r##"use actix_web::{get, web, App, HttpServer, Responder};

#[get("/")]
async fn index() -> impl Responder {
    "Hello from {{name}}!"
}

#[get("/hello/{name}")]
async fn hello(name: web::Path<String>) -> impl Responder {
    format!("Hello, {name}!")
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    println!("Listening on http://127.0.0.1:8080");
    HttpServer::new(|| App::new().service(index).service(hello))
        .bind(("127.0.0.1", 8080))?
        .run()
        .await
}
"##,
            ),
        ],
        tests: &[],
        run: Some("cargo run"),
        test_run: None,
        gitignore: "/target\n",
        main: "src/main.rs",
    },
    Starter {
        title: "egui Desktop App",
        subtitle: "Rust · eframe · immediate-mode GUI",
        language: "Rust",
        build: "Cargo",
        default_name: "egui-app",
        files: &[
            (
                "Cargo.toml",
                "[package]\nname = \"{{kebab}}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\neframe = \"0.29\"\n",
            ),
            (
                "src/main.rs",
                r##"use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([420.0, 260.0]),
        ..Default::default()
    };
    eframe::run_native("{{name}}", options, Box::new(|_cc| Ok(Box::<App>::default())))
}

#[derive(Default)]
struct App {
    name: String,
    clicks: u32,
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("{{name}}");
            ui.horizontal(|ui| {
                ui.label("Your name:");
                ui.text_edit_singleline(&mut self.name);
            });
            if ui.button("Click me").clicked() {
                self.clicks += 1;
            }
            ui.label(format!("Hello, {}! ({} clicks)", self.name, self.clicks));
        });
    }
}
"##,
            ),
        ],
        tests: &[],
        run: Some("cargo run"),
        test_run: None,
        gitignore: "/target\n",
        main: "src/main.rs",
    },
    Starter {
        title: "Bevy Game",
        subtitle: "Rust · Bevy 0.14 · 2D",
        language: "Rust",
        build: "Cargo",
        default_name: "bevy-game",
        files: &[
            (
                "Cargo.toml",
                "[package]\nname = \"{{kebab}}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nbevy = \"0.14\"\n\n# Fast enough debug builds for a game.\n[profile.dev]\nopt-level = 1\n\n[profile.dev.package.\"*\"]\nopt-level = 3\n",
            ),
            (
                "src/main.rs",
                r##"use bevy::prelude::*;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "{{name}}".into(),
                ..default()
            }),
            ..default()
        }))
        .add_systems(Startup, setup)
        .add_systems(Update, (spin, steer))
        .run();
}

#[derive(Component)]
struct Player;

fn setup(mut commands: Commands) {
    commands.spawn(Camera2dBundle::default());
    commands.spawn((
        SpriteBundle {
            sprite: Sprite {
                color: Color::srgb(0.36, 0.48, 1.0),
                custom_size: Some(Vec2::splat(64.0)),
                ..default()
            },
            ..default()
        },
        Player,
    ));
}

fn spin(time: Res<Time>, mut q: Query<&mut Transform, With<Player>>) {
    for mut t in &mut q {
        t.rotate_z(time.delta_seconds());
    }
}

/// Arrow keys move the square.
fn steer(keys: Res<ButtonInput<KeyCode>>, time: Res<Time>, mut q: Query<&mut Transform, With<Player>>) {
    let mut dir = Vec3::ZERO;
    for (key, d) in [
        (KeyCode::ArrowLeft, Vec3::NEG_X),
        (KeyCode::ArrowRight, Vec3::X),
        (KeyCode::ArrowUp, Vec3::Y),
        (KeyCode::ArrowDown, Vec3::NEG_Y),
    ] {
        if keys.pressed(key) {
            dir += d;
        }
    }
    for mut t in &mut q {
        t.translation += dir * 300.0 * time.delta_seconds();
    }
}
"##,
            ),
        ],
        tests: &[],
        run: Some("cargo run"),
        test_run: None,
        gitignore: "/target\n",
        main: "src/main.rs",
    },
    Starter {
        title: "WebAssembly Library",
        subtitle: "Rust · wasm-bindgen · wasm-pack",
        language: "Rust",
        build: "Cargo",
        default_name: "wasm-lib",
        files: &[
            (
                "Cargo.toml",
                "[package]\nname = \"{{kebab}}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[lib]\ncrate-type = [\"cdylib\", \"rlib\"]\n\n[dependencies]\nwasm-bindgen = \"0.2\"\n",
            ),
            (
                "src/lib.rs",
                "use wasm_bindgen::prelude::*;\n\n/// Callable from JavaScript: `greeting(\"Ada\")`.\n#[wasm_bindgen]\npub fn greeting(name: &str) -> String {\n    format!(\"Hello, {name}!\")\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn greets_by_name() {\n        assert_eq!(super::greeting(\"Ada\"), \"Hello, Ada!\");\n    }\n}\n",
            ),
            (
                "index.html",
                r##"<!doctype html>
<html lang="en">
  <head><meta charset="utf-8" /><title>{{name}}</title></head>
  <body>
    <h1 id="out">Loading…</h1>
    <!-- Build first: wasm-pack build --target web -->
    <script type="module">
      import init, { greeting } from './pkg/{{snake}}.js';
      await init();
      document.getElementById('out').textContent = greeting('{{name}}');
    </script>
  </body>
</html>
"##,
            ),
        ],
        tests: &[],
        run: Some("cargo test"),
        test_run: None,
        gitignore: "/target\n/pkg\n",
        main: "src/lib.rs",
    },
];
