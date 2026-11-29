//! Starter projects for File › New Project beyond the built-in templates:
//! web front ends, and one per language with a toolchain the server-only
//! languages run on. Each is data: files with placeholders, an optional
//! sample test, the run (and test) command written to
//! `.daedalus/run.toml`, and what `.gitignore` gets.
//!
//! Placeholders in paths and contents: `{{name}}` (as typed),
//! `{{snake}}` (`my_app`), `{{kebab}}` (`my-app`), `{{Pascal}}` (`MyApp`).

/// One starter project.
#[derive(Clone, Copy, Debug)]
pub struct Starter {
    pub title: &'static str,
    pub subtitle: &'static str,
    /// The language filter it shows under (a `Language` display name).
    pub language: &'static str,
    /// Its build tool, shown as the only build option.
    pub build: &'static str,
    pub default_name: &'static str,
    pub files: &'static [(&'static str, &'static str)],
    /// Written when "Sample tests" is on.
    pub tests: &'static [(&'static str, &'static str)],
    /// Run configuration command line; `None` when the IDE detects one
    /// itself (an npm `dev` or `start` script).
    pub run: Option<&'static str>,
    /// Test configuration command line, added with the sample tests.
    pub test_run: Option<&'static str>,
    pub gitignore: &'static str,
    /// File the editor opens after creation.
    pub main: &'static str,
}

/// Values for the placeholders, from the project name.
pub struct Names {
    pub name: String,
    pub snake: String,
    pub kebab: String,
    pub pascal: String,
}

impl Names {
    pub fn new(name: &str) -> Self {
        let words: Vec<String> = name
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_ascii_lowercase)
            .collect();
        let words = if words.is_empty() {
            vec!["app".to_owned()]
        } else {
            words
        };
        let lead = |s: String, prefix: &str| {
            if s.starts_with(|c: char| c.is_ascii_digit()) {
                format!("{prefix}{s}")
            } else {
                s
            }
        };
        let pascal: String = words
            .iter()
            .map(|w| {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                    .unwrap_or_default()
            })
            .collect();
        Self {
            name: name.to_owned(),
            snake: lead(words.join("_"), "app_"),
            kebab: lead(words.join("-"), "app-"),
            pascal: lead(pascal, "App"),
        }
    }

    pub fn fill(&self, text: &str) -> String {
        text.replace("{{name}}", &self.name)
            .replace("{{snake}}", &self.snake)
            .replace("{{kebab}}", &self.kebab)
            .replace("{{Pascal}}", &self.pascal)
    }
}

const VUE_INDEX: &str = r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{name}}</title>
  </head>
  <body>
    <div id="app"></div>
    <script type="module" src="/src/main.ts"></script>
  </body>
</html>
"##;

const SVELTE_INDEX: &str = r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{name}}</title>
  </head>
  <body>
    <div id="app"></div>
    <script type="module" src="/src/main.js"></script>
  </body>
</html>
"##;

const REACT_INDEX: &str = r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{name}}</title>
  </head>
  <body>
    <div id="root"></div>
    <script type="module" src="/src/main.tsx"></script>
  </body>
</html>
"##;

/// Every starter, in the order the wizard shows them.
pub static STARTERS: &[Starter] = &[
    Starter {
        title: "Static Website",
        subtitle: "HTML · CSS · JavaScript",
        language: "HTML",
        build: "None (python3 -m http.server)",
        default_name: "website",
        files: &[
            (
                "index.html",
                r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{name}}</title>
    <link rel="stylesheet" href="style.css" />
  </head>
  <body>
    <main>
      <h1 id="greeting">{{name}}</h1>
      <button id="wave" type="button">Say hello</button>
    </main>
    <script src="script.js"></script>
  </body>
</html>
"##,
            ),
            (
                "style.css",
                r##":root {
  color-scheme: light dark;
  font-family: system-ui, sans-serif;
}

main {
  max-width: 40rem;
  margin: 4rem auto;
  padding: 0 1rem;
}

button {
  padding: 0.5rem 1rem;
  border-radius: 0.4rem;
}
"##,
            ),
            (
                "script.js",
                r##"const greeting = document.querySelector("#greeting");

document.querySelector("#wave").addEventListener("click", () => {
  greeting.textContent = "Hello, {{name}}!";
});
"##,
            ),
        ],
        tests: &[],
        run: Some("python3 -m http.server 8000"),
        test_run: None,
        gitignore: "",
        main: "index.html",
    },
    Starter {
        title: "Node.js App",
        subtitle: "JavaScript · npm · node --test",
        language: "JavaScript",
        build: "npm",
        default_name: "node-app",
        files: &[
            (
                "package.json",
                r##"{
  "name": "{{kebab}}",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "start": "node src/index.js",
    "test": "node --test"
  }
}
"##,
            ),
            (
                "src/greeting.js",
                "export function greeting(name) {\n  return `Hello, ${name}!`;\n}\n",
            ),
            (
                "src/index.js",
                "import { greeting } from \"./greeting.js\";\n\nconsole.log(greeting(\"{{name}}\"));\n",
            ),
        ],
        tests: &[(
            "test/greeting.test.js",
            "import { test } from \"node:test\";\nimport assert from \"node:assert/strict\";\nimport { greeting } from \"../src/greeting.js\";\n\ntest(\"greets by name\", () => {\n  assert.equal(greeting(\"maze\"), \"Hello, maze!\");\n});\n",
        )],
        run: Some("npm start"),
        test_run: Some("npm test"),
        gitignore: "node_modules/\n",
        main: "src/index.js",
    },
    Starter {
        title: "React (Vite)",
        subtitle: "TypeScript · React 18 · Vite",
        language: "TypeScript",
        build: "Vite",
        default_name: "react-app",
        files: &[
            (
                "package.json",
                r##"{
  "name": "{{kebab}}",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc && vite build",
    "preview": "vite preview"
  },
  "dependencies": {
    "react": "^18.3.1",
    "react-dom": "^18.3.1"
  },
  "devDependencies": {
    "@types/react": "^18.3.12",
    "@types/react-dom": "^18.3.1",
    "@vitejs/plugin-react": "^4.3.4",
    "typescript": "~5.6.3",
    "vite": "^6.0.3"
  }
}
"##,
            ),
            (
                "tsconfig.json",
                r##"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "jsx": "react-jsx",
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true
  },
  "include": ["src"]
}
"##,
            ),
            (
                "vite.config.ts",
                "import { defineConfig } from \"vite\";\nimport react from \"@vitejs/plugin-react\";\n\nexport default defineConfig({\n  plugins: [react()],\n});\n",
            ),
            ("index.html", REACT_INDEX),
            (
                "src/main.tsx",
                "import { StrictMode } from \"react\";\nimport { createRoot } from \"react-dom/client\";\nimport App from \"./App\";\n\ncreateRoot(document.getElementById(\"root\")!).render(\n  <StrictMode>\n    <App />\n  </StrictMode>,\n);\n",
            ),
            (
                "src/App.tsx",
                "import { useState } from \"react\";\n\nexport default function App() {\n  const [count, setCount] = useState(0);\n  return (\n    <main>\n      <h1>Hello, {{name}}!</h1>\n      <button onClick={() => setCount((c) => c + 1)}>Clicked {count} times</button>\n    </main>\n  );\n}\n",
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: "node_modules/\ndist/\n",
        main: "src/App.tsx",
    },
    Starter {
        title: "Vue (Vite)",
        subtitle: "Vue 3 · TypeScript · Vite",
        language: "Vue",
        build: "Vite",
        default_name: "vue-app",
        files: &[
            (
                "package.json",
                r##"{
  "name": "{{kebab}}",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "vite build",
    "preview": "vite preview"
  },
  "dependencies": {
    "vue": "^3.5.13"
  },
  "devDependencies": {
    "@vitejs/plugin-vue": "^5.2.1",
    "typescript": "~5.6.3",
    "vite": "^6.0.3"
  }
}
"##,
            ),
            (
                "tsconfig.json",
                r##"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "lib": ["ES2022", "DOM"],
    "jsx": "preserve",
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true
  },
  "include": ["src/**/*.ts", "src/**/*.vue"]
}
"##,
            ),
            (
                "vite.config.ts",
                "import { defineConfig } from \"vite\";\nimport vue from \"@vitejs/plugin-vue\";\n\nexport default defineConfig({\n  plugins: [vue()],\n});\n",
            ),
            ("index.html", VUE_INDEX),
            (
                "src/env.d.ts",
                "declare module \"*.vue\" {\n  import type { DefineComponent } from \"vue\";\n  const component: DefineComponent;\n  export default component;\n}\n",
            ),
            (
                "src/main.ts",
                "import { createApp } from \"vue\";\nimport App from \"./App.vue\";\n\ncreateApp(App).mount(\"#app\");\n",
            ),
            (
                "src/App.vue",
                "<script setup lang=\"ts\">\nimport { ref } from \"vue\";\n\nconst count = ref(0);\n</script>\n\n<template>\n  <main>\n    <h1>Hello, {{name}}!</h1>\n    <button @click=\"count++\">Clicked {{ count }} times</button>\n  </main>\n</template>\n\n<style scoped>\nmain {\n  font-family: system-ui, sans-serif;\n}\n</style>\n",
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: "node_modules/\ndist/\n",
        main: "src/App.vue",
    },
    Starter {
        title: "Svelte (Vite)",
        subtitle: "Svelte 5 · Vite",
        language: "Svelte",
        build: "Vite",
        default_name: "svelte-app",
        files: &[
            (
                "package.json",
                r##"{
  "name": "{{kebab}}",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "vite build",
    "preview": "vite preview"
  },
  "devDependencies": {
    "@sveltejs/vite-plugin-svelte": "^5.0.3",
    "svelte": "^5.15.0",
    "vite": "^6.0.3"
  }
}
"##,
            ),
            (
                "vite.config.js",
                "import { defineConfig } from \"vite\";\nimport { svelte } from \"@sveltejs/vite-plugin-svelte\";\n\nexport default defineConfig({\n  plugins: [svelte()],\n});\n",
            ),
            (
                "svelte.config.js",
                "import { vitePreprocess } from \"@sveltejs/vite-plugin-svelte\";\n\nexport default {\n  preprocess: vitePreprocess(),\n};\n",
            ),
            ("index.html", SVELTE_INDEX),
            (
                "src/main.js",
                "import { mount } from \"svelte\";\nimport App from \"./App.svelte\";\n\nexport default mount(App, { target: document.getElementById(\"app\") });\n",
            ),
            (
                "src/App.svelte",
                "<script>\n  let count = $state(0);\n</script>\n\n<main>\n  <h1>Hello, {{name}}!</h1>\n  <button onclick={() => count++}>Clicked {count} times</button>\n</main>\n\n<style>\n  main {\n    font-family: system-ui, sans-serif;\n  }\n</style>\n",
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: "node_modules/\ndist/\n",
        main: "src/App.svelte",
    },
    Starter {
        title: "C Make",
        subtitle: "C17 · Make",
        language: "C",
        build: "Make",
        default_name: "c-app",
        files: &[
            (
                "Makefile",
                "CC ?= cc\nCFLAGS ?= -std=c17 -Wall -Wextra -O2\n\nbuild/{{snake}}: src/main.c src/greeting.c src/greeting.h\n\tmkdir -p build\n\t$(CC) $(CFLAGS) -o $@ src/main.c src/greeting.c\n\nrun: build/{{snake}}\n\t./build/{{snake}}\n\nbuild/tests: tests/greeting_test.c src/greeting.c src/greeting.h\n\tmkdir -p build\n\t$(CC) $(CFLAGS) -Isrc -o $@ tests/greeting_test.c src/greeting.c\n\ntest: build/tests\n\t./build/tests\n\nclean:\n\trm -rf build\n\n.PHONY: run test clean\n",
            ),
            (
                "src/greeting.h",
                "#pragma once\n#include <stddef.h>\n\nvoid greeting(char *out, size_t size, const char *name);\n",
            ),
            (
                "src/greeting.c",
                "#include <stdio.h>\n#include \"greeting.h\"\n\nvoid greeting(char *out, size_t size, const char *name) {\n    snprintf(out, size, \"Hello, %s!\", name);\n}\n",
            ),
            (
                "src/main.c",
                "#include <stdio.h>\n#include \"greeting.h\"\n\nint main(void) {\n    char text[64];\n    greeting(text, sizeof text, \"{{name}}\");\n    puts(text);\n    return 0;\n}\n",
            ),
        ],
        tests: &[(
            "tests/greeting_test.c",
            "#include <assert.h>\n#include <string.h>\n#include \"greeting.h\"\n\nint main(void) {\n    char text[64];\n    greeting(text, sizeof text, \"maze\");\n    assert(strcmp(text, \"Hello, maze!\") == 0);\n    return 0;\n}\n",
        )],
        run: Some("make run"),
        test_run: Some("make test"),
        gitignore: "/build/\n",
        main: "src/main.c",
    },
    Starter {
        title: "Shell Script",
        subtitle: "Bash",
        language: "Shell Script",
        build: "None",
        default_name: "script",
        files: &[(
            "main.sh",
            "#!/usr/bin/env bash\nset -euo pipefail\n\ngreeting() {\n  printf 'Hello, %s!\\n' \"$1\"\n}\n\ngreeting \"{{name}}\"\n",
        )],
        tests: &[],
        run: Some("bash main.sh"),
        test_run: None,
        gitignore: "",
        main: "main.sh",
    },
    Starter {
        title: "C# Console",
        subtitle: ".NET 8 · dotnet",
        language: "C#",
        build: "dotnet",
        default_name: "console-app",
        files: &[
            (
                "{{Pascal}}.csproj",
                r##"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <TargetFramework>net8.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
  </PropertyGroup>

</Project>
"##,
            ),
            (
                "Program.cs",
                "static string Greeting(string name) => $\"Hello, {name}!\";\n\nConsole.WriteLine(Greeting(\"{{name}}\"));\n",
            ),
        ],
        tests: &[],
        run: Some("dotnet run"),
        test_run: None,
        gitignore: "bin/\nobj/\n",
        main: "Program.cs",
    },
    Starter {
        title: "F# Console",
        subtitle: ".NET 8 · dotnet",
        language: "F#",
        build: "dotnet",
        default_name: "fsharp-app",
        files: &[
            (
                "{{Pascal}}.fsproj",
                r##"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <TargetFramework>net8.0</TargetFramework>
  </PropertyGroup>

  <ItemGroup>
    <Compile Include="Program.fs" />
  </ItemGroup>

</Project>
"##,
            ),
            (
                "Program.fs",
                "let greeting name = sprintf \"Hello, %s!\" name\n\n[<EntryPoint>]\nlet main _ =\n    printfn \"%s\" (greeting \"{{name}}\")\n    0\n",
            ),
        ],
        tests: &[],
        run: Some("dotnet run"),
        test_run: None,
        gitignore: "bin/\nobj/\n",
        main: "Program.fs",
    },
    Starter {
        title: "Ruby Script",
        subtitle: "Ruby · Bundler · Minitest",
        language: "Ruby",
        build: "Bundler",
        default_name: "ruby-app",
        files: &[
            (
                "Gemfile",
                "# frozen_string_literal: true\n\nsource \"https://rubygems.org\"\n\ngem \"minitest\", group: :test\n",
            ),
            (
                "lib/{{snake}}.rb",
                "# frozen_string_literal: true\n\nmodule {{Pascal}}\n  def self.greeting(name)\n    \"Hello, #{name}!\"\n  end\nend\n",
            ),
            (
                "main.rb",
                "# frozen_string_literal: true\n\nrequire_relative \"lib/{{snake}}\"\n\nputs {{Pascal}}.greeting(\"{{name}}\")\n",
            ),
        ],
        tests: &[(
            "test/test_{{snake}}.rb",
            "# frozen_string_literal: true\n\nrequire \"minitest/autorun\"\nrequire_relative \"../lib/{{snake}}\"\n\nclass Test{{Pascal}} < Minitest::Test\n  def test_greeting\n    assert_equal \"Hello, maze!\", {{Pascal}}.greeting(\"maze\")\n  end\nend\n",
        )],
        run: Some("ruby main.rb"),
        test_run: Some("ruby -Ilib test/test_{{snake}}.rb"),
        gitignore: ".bundle/\nvendor/\n",
        main: "main.rb",
    },
    Starter {
        title: "PHP Script",
        subtitle: "PHP 8 · Composer",
        language: "PHP",
        build: "Composer",
        default_name: "php-app",
        files: &[
            (
                "composer.json",
                r##"{
    "name": "daedalus/{{kebab}}",
    "type": "project",
    "require": {
        "php": ">=8.1"
    },
    "autoload": {
        "psr-4": {
            "App\\": "src/"
        }
    }
}
"##,
            ),
            (
                "src/Greeting.php",
                "<?php\n\ndeclare(strict_types=1);\n\nnamespace App;\n\nfinal class Greeting\n{\n    public static function for(string $name): string\n    {\n        return \"Hello, {$name}!\";\n    }\n}\n",
            ),
            (
                "index.php",
                "<?php\n\ndeclare(strict_types=1);\n\nrequire __DIR__ . '/src/Greeting.php';\n\necho App\\Greeting::for('{{name}}'), PHP_EOL;\n",
            ),
        ],
        tests: &[],
        run: Some("php index.php"),
        test_run: None,
        gitignore: "vendor/\n",
        main: "index.php",
    },
    Starter {
        title: "Zig Program",
        subtitle: "Zig · zig run / zig test",
        language: "Zig",
        build: "zig",
        default_name: "zig-app",
        files: &[(
            "src/main.zig",
            r##"const std = @import("std");

pub fn greeting(buf: []u8, name: []const u8) ![]u8 {
    return std.fmt.bufPrint(buf, "Hello, {s}!", .{name});
}

pub fn main() !void {
    var buf: [128]u8 = undefined;
    std.debug.print("{s}\n", .{try greeting(&buf, "{{name}}")});
}

test "greets by name" {
    var buf: [128]u8 = undefined;
    try std.testing.expectEqualStrings("Hello, maze!", try greeting(&buf, "maze"));
}
"##,
        )],
        tests: &[],
        run: Some("zig run src/main.zig"),
        test_run: Some("zig test src/main.zig"),
        gitignore: ".zig-cache/\nzig-out/\n",
        main: "src/main.zig",
    },
    Starter {
        title: "Haskell (Cabal)",
        subtitle: "GHC · Cabal",
        language: "Haskell",
        build: "Cabal",
        default_name: "haskell-app",
        files: &[
            (
                "{{kebab}}.cabal",
                "cabal-version:      3.0\nname:               {{kebab}}\nversion:            0.1.0.0\nbuild-type:         Simple\n\nexecutable {{kebab}}\n    main-is:          Main.hs\n    hs-source-dirs:   app\n    build-depends:    base >=4 && <5\n    default-language: Haskell2010\n",
            ),
            (
                "app/Main.hs",
                "module Main (main) where\n\ngreeting :: String -> String\ngreeting name = \"Hello, \" ++ name ++ \"!\"\n\nmain :: IO ()\nmain = putStrLn (greeting \"{{name}}\")\n",
            ),
        ],
        tests: &[],
        run: Some("cabal run"),
        test_run: None,
        gitignore: "dist-newstyle/\n",
        main: "app/Main.hs",
    },
    Starter {
        title: "Elixir (Mix)",
        subtitle: "Elixir · Mix · ExUnit",
        language: "Elixir",
        build: "Mix",
        default_name: "elixir_app",
        files: &[
            (
                "mix.exs",
                "defmodule {{Pascal}}.MixProject do\n  use Mix.Project\n\n  def project do\n    [\n      app: :{{snake}},\n      version: \"0.1.0\",\n      elixir: \"~> 1.15\",\n      start_permanent: Mix.env() == :prod,\n      deps: []\n    ]\n  end\n\n  def application do\n    [extra_applications: [:logger]]\n  end\nend\n",
            ),
            (
                "lib/{{snake}}.ex",
                "defmodule {{Pascal}} do\n  @moduledoc \"Greets.\"\n\n  def greeting(name), do: \"Hello, #{name}!\"\nend\n",
            ),
            (
                ".formatter.exs",
                "[inputs: [\"{mix,.formatter}.exs\", \"{lib,test}/**/*.{ex,exs}\"]]\n",
            ),
        ],
        tests: &[
            ("test/test_helper.exs", "ExUnit.start()\n"),
            (
                "test/{{snake}}_test.exs",
                "defmodule {{Pascal}}Test do\n  use ExUnit.Case\n\n  test \"greets by name\" do\n    assert {{Pascal}}.greeting(\"maze\") == \"Hello, maze!\"\n  end\nend\n",
            ),
        ],
        run: Some("mix run -e 'IO.puts({{Pascal}}.greeting(\"{{name}}\"))'"),
        test_run: Some("mix test"),
        gitignore: "/_build/\n/deps/\n*.ez\n",
        main: "lib/{{snake}}.ex",
    },
    Starter {
        title: "Dart Console",
        subtitle: "Dart 3 · pub",
        language: "Dart",
        build: "pub",
        default_name: "dart_app",
        files: &[
            (
                "pubspec.yaml",
                "name: {{snake}}\ndescription: A console app.\nversion: 0.1.0\npublish_to: none\n\nenvironment:\n  sdk: ^3.5.0\n\ndev_dependencies:\n  test: ^1.25.0\n",
            ),
            (
                "lib/{{snake}}.dart",
                "String greeting(String name) => 'Hello, $name!';\n",
            ),
            (
                "bin/{{snake}}.dart",
                "import 'package:{{snake}}/{{snake}}.dart';\n\nvoid main() {\n  print(greeting('{{name}}'));\n}\n",
            ),
        ],
        tests: &[(
            "test/{{snake}}_test.dart",
            "import 'package:{{snake}}/{{snake}}.dart';\nimport 'package:test/test.dart';\n\nvoid main() {\n  test('greets by name', () {\n    expect(greeting('maze'), 'Hello, maze!');\n  });\n}\n",
        )],
        run: Some("dart run"),
        test_run: Some("dart test"),
        gitignore: ".dart_tool/\nbuild/\n",
        main: "bin/{{snake}}.dart",
    },
    Starter {
        title: "Scala (scala-cli)",
        subtitle: "Scala 3 · scala-cli · munit",
        language: "Scala",
        build: "scala-cli",
        default_name: "scala-app",
        files: &[(
            "main.scala",
            "//> using scala 3.6.2\n\ndef greeting(name: String): String = s\"Hello, $name!\"\n\n@main def run(): Unit =\n  println(greeting(\"{{name}}\"))\n",
        )],
        tests: &[(
            "greeting.test.scala",
            "//> using test.dep org.scalameta::munit::1.0.3\n\nclass GreetingSuite extends munit.FunSuite:\n  test(\"greets by name\") {\n    assertEquals(greeting(\"maze\"), \"Hello, maze!\")\n  }\n",
        )],
        run: Some("scala-cli run ."),
        test_run: Some("scala-cli test ."),
        gitignore: ".scala-build/\n.bsp/\n",
        main: "main.scala",
    },
    Starter {
        title: "Lua Script",
        subtitle: "Lua 5.4",
        language: "Lua",
        build: "None",
        default_name: "lua-app",
        files: &[(
            "main.lua",
            "local function greeting(name)\n  return \"Hello, \" .. name .. \"!\"\nend\n\nprint(greeting(\"{{name}}\"))\n",
        )],
        tests: &[],
        run: Some("lua main.lua"),
        test_run: None,
        gitignore: "",
        main: "main.lua",
    },
    Starter {
        title: "Perl Script",
        subtitle: "Perl 5",
        language: "Perl",
        build: "None",
        default_name: "perl-app",
        files: &[(
            "main.pl",
            "#!/usr/bin/env perl\nuse strict;\nuse warnings;\n\nsub greeting {\n    my ($name) = @_;\n    return \"Hello, $name!\";\n}\n\nprint greeting('{{name}}'), \"\\n\";\n",
        )],
        tests: &[],
        run: Some("perl main.pl"),
        test_run: None,
        gitignore: "",
        main: "main.pl",
    },
    Starter {
        title: "Julia Script",
        subtitle: "Julia",
        language: "Julia",
        build: "None",
        default_name: "julia-app",
        files: &[(
            "main.jl",
            "greeting(name) = \"Hello, $(name)!\"\n\nprintln(greeting(\"{{name}}\"))\n",
        )],
        tests: &[],
        run: Some("julia main.jl"),
        test_run: None,
        gitignore: "",
        main: "main.jl",
    },
    Starter {
        title: "R Script",
        subtitle: "R · Rscript",
        language: "R",
        build: "None",
        default_name: "r-analysis",
        files: &[(
            "main.R",
            "greeting <- function(name) paste0(\"Hello, \", name, \"!\")\n\ncat(greeting(\"{{name}}\"), \"\\n\")\n",
        )],
        tests: &[],
        run: Some("Rscript main.R"),
        test_run: None,
        gitignore: ".Rhistory\n.RData\n",
        main: "main.R",
    },
    Starter {
        title: "OCaml (dune)",
        subtitle: "OCaml · dune",
        language: "OCaml",
        build: "dune",
        default_name: "ocaml_app",
        files: &[
            ("dune-project", "(lang dune 3.0)\n"),
            ("bin/dune", "(executable\n (name main))\n"),
            (
                "bin/main.ml",
                "let greeting name = \"Hello, \" ^ name ^ \"!\"\n\nlet () = print_endline (greeting \"{{name}}\")\n",
            ),
        ],
        tests: &[],
        run: Some("dune exec ./bin/main.exe"),
        test_run: None,
        gitignore: "_build/\n",
        main: "bin/main.ml",
    },
    Starter {
        title: "Clojure (deps.edn)",
        subtitle: "Clojure 1.12 · Clojure CLI",
        language: "Clojure",
        build: "Clojure CLI",
        default_name: "clojure-app",
        files: &[
            (
                "deps.edn",
                "{:paths [\"src\"]\n :deps {org.clojure/clojure {:mvn/version \"1.12.0\"}}}\n",
            ),
            (
                "src/{{snake}}/core.clj",
                "(ns {{kebab}}.core\n  (:gen-class))\n\n(defn greeting [name]\n  (str \"Hello, \" name \"!\"))\n\n(defn -main [& _args]\n  (println (greeting \"{{name}}\")))\n",
            ),
        ],
        tests: &[],
        run: Some("clojure -M -m {{kebab}}.core"),
        test_run: None,
        gitignore: ".cpcache/\n.lsp/\n.clj-kondo/.cache/\n",
        main: "src/{{snake}}/core.clj",
    },
    Starter {
        title: "Swift Package",
        subtitle: "Swift 5.9 · SwiftPM",
        language: "Swift",
        build: "SwiftPM",
        default_name: "swift-app",
        files: &[
            (
                "Package.swift",
                "// swift-tools-version:5.9\nimport PackageDescription\n\nlet package = Package(\n    name: \"{{Pascal}}\",\n    targets: [\n        .executableTarget(name: \"{{Pascal}}\", path: \"Sources/{{Pascal}}\")\n    ]\n)\n",
            ),
            (
                "Sources/{{Pascal}}/main.swift",
                "func greeting(_ name: String) -> String {\n    \"Hello, \\(name)!\"\n}\n\nprint(greeting(\"{{name}}\"))\n",
            ),
        ],
        tests: &[],
        run: Some("swift run"),
        test_run: None,
        gitignore: ".build/\n.swiftpm/\n",
        main: "Sources/{{Pascal}}/main.swift",
    },
    Starter {
        title: "Nim Program",
        subtitle: "Nim · nimble",
        language: "Nim",
        build: "nimble",
        default_name: "nim_app",
        files: &[
            (
                "{{snake}}.nimble",
                "version       = \"0.1.0\"\nauthor        = \"\"\ndescription   = \"A Nim program\"\nlicense       = \"MIT\"\nsrcDir        = \"src\"\nbin           = @[\"{{snake}}\"]\n\nrequires \"nim >= 2.0.0\"\n",
            ),
            (
                "src/{{snake}}.nim",
                "proc greeting(name: string): string =\n  \"Hello, \" & name & \"!\"\n\nwhen isMainModule:\n  echo greeting(\"{{name}}\")\n",
            ),
        ],
        tests: &[],
        run: Some("nim c -r --hints:off --outdir:build src/{{snake}}.nim"),
        test_run: None,
        gitignore: "build/\nnimcache/\n",
        main: "src/{{snake}}.nim",
    },
    Starter {
        title: "Crystal Program",
        subtitle: "Crystal · shards",
        language: "Crystal",
        build: "shards",
        default_name: "crystal_app",
        files: &[
            (
                "shard.yml",
                "name: {{snake}}\nversion: 0.1.0\n\ntargets:\n  {{snake}}:\n    main: src/{{snake}}.cr\n\ncrystal: \">= 1.10.0\"\n",
            ),
            (
                "src/{{snake}}.cr",
                "def greeting(name : String) : String\n  \"Hello, #{name}!\"\nend\n\nputs greeting(\"{{name}}\")\n",
            ),
        ],
        tests: &[],
        run: Some("crystal run src/{{snake}}.cr"),
        test_run: None,
        gitignore: "/bin/\n/lib/\n/.shards/\n",
        main: "src/{{snake}}.cr",
    },
    Starter {
        title: "D (dub)",
        subtitle: "D · dub",
        language: "D",
        build: "dub",
        default_name: "d-app",
        files: &[
            (
                "dub.json",
                "{\n    \"name\": \"{{kebab}}\",\n    \"description\": \"A D program\",\n    \"targetType\": \"executable\"\n}\n",
            ),
            (
                "source/app.d",
                "import std.stdio;\n\nstring greeting(string name)\n{\n    return \"Hello, \" ~ name ~ \"!\";\n}\n\nunittest\n{\n    assert(greeting(\"maze\") == \"Hello, maze!\");\n}\n\nvoid main()\n{\n    writeln(greeting(\"{{name}}\"));\n}\n",
            ),
        ],
        tests: &[],
        run: Some("dub run"),
        test_run: Some("dub test"),
        gitignore: ".dub/\n/{{kebab}}\n*.o\n",
        main: "source/app.d",
    },
    Starter {
        title: "Gleam Project",
        subtitle: "Gleam · gleeunit",
        language: "Gleam",
        build: "gleam",
        default_name: "gleam_app",
        files: &[
            (
                "gleam.toml",
                "name = \"{{snake}}\"\nversion = \"0.1.0\"\n\n[dependencies]\ngleam_stdlib = \">= 0.44.0 and < 2.0.0\"\n\n[dev-dependencies]\ngleeunit = \">= 1.0.0 and < 2.0.0\"\n",
            ),
            (
                "src/{{snake}}.gleam",
                "import gleam/io\n\npub fn greeting(name: String) -> String {\n  \"Hello, \" <> name <> \"!\"\n}\n\npub fn main() {\n  io.println(greeting(\"{{name}}\"))\n}\n",
            ),
        ],
        tests: &[(
            "test/{{snake}}_test.gleam",
            "import gleeunit\nimport gleeunit/should\nimport {{snake}}\n\npub fn main() {\n  gleeunit.main()\n}\n\npub fn greeting_test() {\n  {{snake}}.greeting(\"maze\")\n  |> should.equal(\"Hello, maze!\")\n}\n",
        )],
        run: Some("gleam run"),
        test_run: Some("gleam test"),
        gitignore: "/build/\n*.beam\n",
        main: "src/{{snake}}.gleam",
    },
    Starter {
        title: "Odin Program",
        subtitle: "Odin",
        language: "Odin",
        build: "odin",
        default_name: "odin-app",
        files: &[(
            "main.odin",
            "package main\n\nimport \"core:fmt\"\n\nmain :: proc() {\n\tfmt.printfln(\"Hello, %s!\", \"{{name}}\")\n}\n",
        )],
        tests: &[],
        run: Some("odin run ."),
        test_run: None,
        gitignore: "*.bin\n",
        main: "main.odin",
    },
    Starter {
        title: "V Program",
        subtitle: "V",
        language: "V",
        build: "v",
        default_name: "v_app",
        files: &[
            (
                "v.mod",
                "Module {\n\tname: '{{snake}}'\n\tdescription: 'A V program'\n\tversion: '0.1.0'\n\tdependencies: []\n}\n",
            ),
            (
                "main.v",
                "module main\n\nfn greeting(name string) string {\n\treturn 'Hello, ${name}!'\n}\n\nfn main() {\n\tprintln(greeting('{{name}}'))\n}\n",
            ),
        ],
        tests: &[(
            "main_test.v",
            "module main\n\nfn test_greeting() {\n\tassert greeting('maze') == 'Hello, maze!'\n}\n",
        )],
        run: Some("v run ."),
        test_run: Some("v test ."),
        gitignore: "/{{snake}}\n",
        main: "main.v",
    },
    Starter {
        title: "Fortran Program",
        subtitle: "Fortran 2008 · gfortran or fpm",
        language: "Fortran",
        build: "gfortran",
        default_name: "fortran_app",
        files: &[
            ("fpm.toml", "name = \"{{snake}}\"\nversion = \"0.1.0\"\n"),
            (
                "app/main.f90",
                "program main\n  implicit none\n  print '(a)', greeting('{{name}}')\ncontains\n  function greeting(name) result(text)\n    character(len=*), intent(in) :: name\n    character(len=:), allocatable :: text\n    text = 'Hello, ' // name // '!'\n  end function greeting\nend program main\n",
            ),
        ],
        tests: &[],
        run: Some(
            "sh -c \"mkdir -p build && gfortran -o build/{{snake}} app/main.f90 && ./build/{{snake}}\"",
        ),
        test_run: None,
        gitignore: "/build/\n*.mod\n",
        main: "app/main.f90",
    },
    Starter {
        title: "LaTeX Document",
        subtitle: "LaTeX · latexmk",
        language: "LaTeX",
        build: "latexmk",
        default_name: "paper",
        files: &[(
            "main.tex",
            "\\documentclass[11pt]{article}\n\\usepackage[utf8]{inputenc}\n\\usepackage{amsmath}\n\n\\title{ {{name}} }\n\\author{}\n\\date{\\today}\n\n\\begin{document}\n\\maketitle\n\n\\section{Introduction}\nWrite here.\n\n\\end{document}\n",
        )],
        tests: &[],
        run: Some("latexmk -pdf -interaction=nonstopmode main.tex"),
        test_run: None,
        gitignore: "*.aux\n*.log\n*.fls\n*.fdb_latexmk\n*.out\n*.synctex.gz\n*.pdf\n",
        main: "main.tex",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fill_placeholders() {
        let n = Names::new("my-maze_app");
        assert_eq!(n.snake, "my_maze_app");
        assert_eq!(n.kebab, "my-maze-app");
        assert_eq!(n.pascal, "MyMazeApp");
        assert_eq!(Names::new("2d").pascal, "App2d");
        assert_eq!(Names::new("2d").snake, "app_2d");
        assert_eq!(n.fill("{{Pascal}}/{{snake}}.x"), "MyMazeApp/my_maze_app.x");
    }

    #[test]
    fn starters_are_complete_and_their_languages_exist() {
        let mut titles: Vec<&str> = STARTERS.iter().map(|s| s.title).collect();
        titles.sort_unstable();
        titles.dedup();
        assert_eq!(titles.len(), STARTERS.len(), "duplicate title");
        for s in STARTERS {
            assert!(
                crate::Language::every().any(|l| l.display_name() == s.language),
                "{}: no language {}",
                s.title,
                s.language
            );
            assert!(
                s.files.iter().any(|(p, _)| *p == s.main),
                "{}: main file is not written",
                s.title
            );
            assert!(s.run.is_some() || s.files.iter().any(|(p, _)| *p == "package.json"));
            if !s.tests.is_empty() {
                assert!(
                    s.test_run.is_some(),
                    "{}: tests but no test command",
                    s.title
                );
            }
        }
    }
}
