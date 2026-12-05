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
mod dotnet;
mod go;
mod jvm;
mod mobile;
mod ops;
mod php;
mod python;
mod rust;
mod scripting;
mod web;

/// Every starter, in display order: the original set, then each edition's
/// own (see the `starters/` modules).
pub static STARTERS: std::sync::LazyLock<Vec<&'static Starter>> = std::sync::LazyLock::new(|| {
    [
        BASE,
        dotnet::STARTERS,
        jvm::STARTERS,
        web::STARTERS,
        rust::STARTERS,
        python::STARTERS,
        scripting::STARTERS,
        go::STARTERS,
        mobile::STARTERS,
        ops::STARTERS,
        php::STARTERS,
    ]
    .into_iter()
    .flatten()
    .collect()
});

static BASE: &[Starter] = &[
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
        title: "PHP Web App + MySQL",
        subtitle: "PHP 8 · PDO · MySQL / MariaDB · built-in server",
        language: "PHP",
        build: "Composer",
        default_name: "php-web",
        files: &[
            (
                "composer.json",
                r##"{
    "name": "daedalus/{{kebab}}",
    "type": "project",
    "require": {
        "php": ">=8.1",
        "ext-pdo": "*"
    },
    "require-dev": {
        "phpunit/phpunit": "^11.0"
    },
    "autoload": {
        "psr-4": {
            "App\\": "src/"
        }
    },
    "scripts": {
        "serve": "php -S localhost:8000 -t public"
    }
}
"##,
            ),
            (
                ".env",
                "# Read by src/Env.php and by the Database window (DB_* keys).\nDB_CONNECTION=mysql\nDB_HOST=127.0.0.1\nDB_PORT=3306\nDB_DATABASE={{snake}}\nDB_USERNAME=app\nDB_PASSWORD=app\n",
            ),
            (
                ".env.example",
                "DB_CONNECTION=mysql\nDB_HOST=127.0.0.1\nDB_PORT=3306\nDB_DATABASE={{snake}}\nDB_USERNAME=app\nDB_PASSWORD=\n",
            ),
            (
                "docker-compose.yml",
                "# A local MySQL for this project: docker compose up -d\nservices:\n  mysql:\n    image: mysql:8.4\n    environment:\n      MYSQL_DATABASE: {{snake}}\n      MYSQL_USER: app\n      MYSQL_PASSWORD: app\n      MYSQL_ROOT_PASSWORD: root\n    ports:\n      - \"3306:3306\"\n    volumes:\n      - ./database/schema.sql:/docker-entrypoint-initdb.d/schema.sql:ro\n",
            ),
            (
                "database/schema.sql",
                "-- Run it in the Database window (+ MySQL, or the .env connection).\nCREATE TABLE IF NOT EXISTS notes (\n    id INT AUTO_INCREMENT PRIMARY KEY,\n    title VARCHAR(200) NOT NULL,\n    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\nINSERT INTO notes (title) VALUES ('Hello from {{name}}');\n",
            ),
            (
                "src/Env.php",
                r##"<?php

declare(strict_types=1);

namespace App;

/** Loads KEY=VALUE lines from .env into an array (no overwriting of real env vars). */
final class Env
{
    /** @return array<string, string> */
    public static function load(string $file): array
    {
        $vars = [];
        if (!is_file($file)) {
            return $vars;
        }
        foreach (file($file, FILE_IGNORE_NEW_LINES | FILE_SKIP_EMPTY_LINES) ?: [] as $line) {
            $line = trim($line);
            if ($line === '' || str_starts_with($line, '#') || !str_contains($line, '=')) {
                continue;
            }
            [$key, $value] = array_map('trim', explode('=', $line, 2));
            $vars[$key] = getenv($key) !== false ? (string) getenv($key) : trim($value, "\"'");
        }
        return $vars;
    }
}
"##,
            ),
            (
                "src/Database.php",
                r##"<?php

declare(strict_types=1);

namespace App;

use PDO;

final class Database
{
    /** @param array<string, string> $env */
    public static function connect(array $env): PDO
    {
        $dsn = sprintf(
            'mysql:host=%s;port=%s;dbname=%s;charset=utf8mb4',
            $env['DB_HOST'] ?? '127.0.0.1',
            $env['DB_PORT'] ?? '3306',
            $env['DB_DATABASE'] ?? '',
        );
        return new PDO($dsn, $env['DB_USERNAME'] ?? 'root', $env['DB_PASSWORD'] ?? '', [
            PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION,
            PDO::ATTR_DEFAULT_FETCH_MODE => PDO::FETCH_ASSOC,
        ]);
    }
}
"##,
            ),
            (
                "src/NoteRepository.php",
                r##"<?php

declare(strict_types=1);

namespace App;

use PDO;

final class NoteRepository
{
    public function __construct(private PDO $db)
    {
    }

    /** @return list<array{id: int, title: string, created_at: string}> */
    public function latest(int $limit = 20): array
    {
        $stmt = $this->db->prepare('SELECT id, title, created_at FROM notes ORDER BY id DESC LIMIT :limit');
        $stmt->bindValue(':limit', $limit, PDO::PARAM_INT);
        $stmt->execute();
        return $stmt->fetchAll();
    }

    public function add(string $title): void
    {
        $this->db->prepare('INSERT INTO notes (title) VALUES (?)')->execute([$title]);
    }
}
"##,
            ),
            (
                "public/index.php",
                r##"<?php

declare(strict_types=1);

spl_autoload_register(function (string $class): void {
    $file = __DIR__ . '/../src/' . str_replace(['App\\', '\\'], ['', '/'], $class) . '.php';
    if (is_file($file)) {
        require $file;
    }
});

use App\Database;
use App\Env;
use App\NoteRepository;

$error = null;
$notes = [];
try {
    $repo = new NoteRepository(Database::connect(Env::load(__DIR__ . '/../.env')));
    if ($_SERVER['REQUEST_METHOD'] === 'POST' && trim($_POST['title'] ?? '') !== '') {
        $repo->add(trim($_POST['title']));
        header('Location: /');
        exit;
    }
    $notes = $repo->latest();
} catch (PDOException $e) {
    $error = $e->getMessage();
}

function e(string $s): string
{
    return htmlspecialchars($s, ENT_QUOTES, 'UTF-8');
}
?>
<!doctype html>
<html lang="en">
<head>
    <meta charset="utf-8">
    <title>{{name}}</title>
    <link rel="stylesheet" href="/style.css">
</head>
<body>
    <h1>{{name}}</h1>
    <?php if ($error !== null): ?>
        <p class="error">Database: <?= e($error) ?><br>Start MySQL (docker compose up -d) and check .env.</p>
    <?php endif; ?>
    <form method="post">
        <input name="title" placeholder="New note" required>
        <button>Add</button>
    </form>
    <ul>
        <?php foreach ($notes as $note): ?>
            <li><?= e($note['title']) ?> <small><?= e($note['created_at']) ?></small></li>
        <?php endforeach; ?>
    </ul>
</body>
</html>
"##,
            ),
            (
                "public/style.css",
                "body { font-family: system-ui, sans-serif; max-width: 40rem; margin: 3rem auto; padding: 0 1rem; }\n.error { color: #b42318; }\nsmall { color: #667085; }\n",
            ),
        ],
        tests: &[(
            "tests/EnvTest.php",
            r##"<?php

declare(strict_types=1);

use App\Env;
use PHPUnit\Framework\TestCase;

final class EnvTest extends TestCase
{
    public function testReadsQuotedValuesAndSkipsComments(): void
    {
        $file = tempnam(sys_get_temp_dir(), 'env');
        file_put_contents($file, "# c\nDB_HOST=\"db\"\nDB_PORT=3307\n");
        $env = Env::load($file);
        self::assertSame('db', $env['DB_HOST']);
        self::assertSame('3307', $env['DB_PORT']);
        unlink($file);
    }
}
"##,
        )],
        run: Some("php -S localhost:8000 -t public"),
        test_run: Some("vendor/bin/phpunit tests"),
        gitignore: "vendor/\n.env\n",
        main: "public/index.php",
    },
    Starter {
        title: "Slim REST API",
        subtitle: "PHP 8 · Slim 4 · Composer",
        language: "PHP",
        build: "Composer",
        default_name: "slim-api",
        files: &[
            (
                "composer.json",
                r##"{
    "name": "daedalus/{{kebab}}",
    "type": "project",
    "require": {
        "php": ">=8.1",
        "slim/slim": "^4.14",
        "slim/psr7": "^1.7"
    },
    "require-dev": {
        "phpunit/phpunit": "^11.0"
    },
    "autoload": {
        "psr-4": {
            "App\\": "src/"
        }
    },
    "scripts": {
        "serve": "php -S localhost:8080 -t public"
    }
}
"##,
            ),
            (
                "src/Greeter.php",
                "<?php\n\ndeclare(strict_types=1);\n\nnamespace App;\n\nfinal class Greeter\n{\n    /** @return array{message: string} */\n    public function greet(string $name): array\n    {\n        return ['message' => \"Hello, {$name}!\"];\n    }\n}\n",
            ),
            (
                "public/index.php",
                r##"<?php

declare(strict_types=1);

use App\Greeter;
use Psr\Http\Message\ResponseInterface as Response;
use Psr\Http\Message\ServerRequestInterface as Request;
use Slim\Factory\AppFactory;

require __DIR__ . '/../vendor/autoload.php';

$app = AppFactory::create();
$app->addErrorMiddleware(true, true, true);

$app->get('/health', function (Request $request, Response $response): Response {
    $response->getBody()->write('{"status":"ok"}');
    return $response->withHeader('Content-Type', 'application/json');
});

$app->get('/hello/{name}', function (Request $request, Response $response, array $args): Response {
    $body = json_encode((new Greeter())->greet($args['name']), JSON_THROW_ON_ERROR);
    $response->getBody()->write($body);
    return $response->withHeader('Content-Type', 'application/json');
});

$app->run();
"##,
            ),
        ],
        tests: &[(
            "tests/GreeterTest.php",
            "<?php\n\ndeclare(strict_types=1);\n\nuse App\\Greeter;\nuse PHPUnit\\Framework\\TestCase;\n\nfinal class GreeterTest extends TestCase\n{\n    public function testGreetsByName(): void\n    {\n        self::assertSame(['message' => 'Hello, maze!'], (new Greeter())->greet('maze'));\n    }\n}\n",
        )],
        run: Some("php -S localhost:8080 -t public"),
        test_run: Some("vendor/bin/phpunit tests"),
        gitignore: "vendor/\n",
        main: "public/index.php",
    },
    Starter {
        title: "PHP Library (PHPUnit)",
        subtitle: "PHP 8 · Composer package · PHPUnit",
        language: "PHP",
        build: "Composer",
        default_name: "php-lib",
        files: &[
            (
                "composer.json",
                r##"{
    "name": "daedalus/{{kebab}}",
    "type": "library",
    "license": "MIT",
    "require": {
        "php": ">=8.1"
    },
    "require-dev": {
        "phpunit/phpunit": "^11.0"
    },
    "autoload": {
        "psr-4": {
            "{{Pascal}}\\": "src/"
        }
    },
    "autoload-dev": {
        "psr-4": {
            "{{Pascal}}\\Tests\\": "tests/"
        }
    }
}
"##,
            ),
            (
                "src/Slug.php",
                "<?php\n\ndeclare(strict_types=1);\n\nnamespace {{Pascal}};\n\nfinal class Slug\n{\n    public static function of(string $text): string\n    {\n        $slug = strtolower(trim((string) preg_replace('/[^A-Za-z0-9]+/', '-', $text), '-'));\n        return $slug === '' ? 'n-a' : $slug;\n    }\n}\n",
            ),
            (
                "phpunit.xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<phpunit bootstrap=\"vendor/autoload.php\" colors=\"true\">\n    <testsuites>\n        <testsuite name=\"default\">\n            <directory>tests</directory>\n        </testsuite>\n    </testsuites>\n</phpunit>\n",
            ),
        ],
        tests: &[(
            "tests/SlugTest.php",
            "<?php\n\ndeclare(strict_types=1);\n\nnamespace {{Pascal}}\\Tests;\n\nuse PHPUnit\\Framework\\TestCase;\nuse {{Pascal}}\\Slug;\n\nfinal class SlugTest extends TestCase\n{\n    public function testMakesUrlSlugs(): void\n    {\n        self::assertSame('hello-maze', Slug::of('Hello, Maze!'));\n        self::assertSame('n-a', Slug::of('!!!'));\n    }\n}\n",
        )],
        run: Some("composer install"),
        test_run: Some("vendor/bin/phpunit"),
        gitignore: "vendor/\ncomposer.lock\n",
        main: "src/Slug.php",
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
    // ---- Generators (IntelliJ-style framework starters) ------------------
    Starter {
        title: "Spring Boot Web",
        subtitle: "Java 21 · Spring Boot 3 · Maven",
        language: "Java",
        build: "Maven",
        default_name: "spring-web",
        files: &[
            (
                "pom.xml",
                r##"<?xml version="1.0" encoding="UTF-8"?>
<project xmlns="http://maven.apache.org/POM/4.0.0"
         xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
         xsi:schemaLocation="http://maven.apache.org/POM/4.0.0 https://maven.apache.org/xsd/maven-4.0.0.xsd">
  <modelVersion>4.0.0</modelVersion>
  <parent>
    <groupId>org.springframework.boot</groupId>
    <artifactId>spring-boot-starter-parent</artifactId>
    <version>3.4.1</version>
    <relativePath/>
  </parent>
  <groupId>com.example</groupId>
  <artifactId>{{kebab}}</artifactId>
  <version>0.1.0</version>
  <properties>
    <java.version>21</java.version>
  </properties>
  <dependencies>
    <dependency>
      <groupId>org.springframework.boot</groupId>
      <artifactId>spring-boot-starter-web</artifactId>
    </dependency>
    <dependency>
      <groupId>org.springframework.boot</groupId>
      <artifactId>spring-boot-starter-test</artifactId>
      <scope>test</scope>
    </dependency>
  </dependencies>
  <build>
    <plugins>
      <plugin>
        <groupId>org.springframework.boot</groupId>
        <artifactId>spring-boot-maven-plugin</artifactId>
      </plugin>
    </plugins>
  </build>
</project>
"##,
            ),
            (
                "src/main/java/com/example/{{snake}}/Application.java",
                r##"package com.example.{{snake}};

import org.springframework.boot.SpringApplication;
import org.springframework.boot.autoconfigure.SpringBootApplication;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.bind.annotation.RestController;

@SpringBootApplication
@RestController
public class Application {

    public static void main(String[] args) {
        SpringApplication.run(Application.class, args);
    }

    @GetMapping("/hello")
    public String hello(@RequestParam(defaultValue = "{{name}}") String name) {
        return "Hello, " + name + "!";
    }
}
"##,
            ),
            (
                "src/main/resources/application.properties",
                "spring.application.name={{kebab}}\nserver.port=8080\n",
            ),
        ],
        tests: &[(
            "src/test/java/com/example/{{snake}}/ApplicationTests.java",
            r##"package com.example.{{snake}};

import static org.junit.jupiter.api.Assertions.assertEquals;

import org.junit.jupiter.api.Test;

class ApplicationTests {

    @Test
    void greets() {
        assertEquals("Hello, Ada!", new Application().hello("Ada"));
    }
}
"##,
        )],
        run: Some("mvn -q spring-boot:run"),
        test_run: Some("mvn -q test"),
        gitignore: "target/\n",
        main: "src/main/java/com/example/{{snake}}/Application.java",
    },
    Starter {
        title: "JavaFX Application",
        subtitle: "Java 21 · JavaFX 21 · Gradle",
        language: "Java",
        build: "Gradle (Kotlin DSL)",
        default_name: "javafx-app",
        files: &[
            ("settings.gradle.kts", "rootProject.name = \"{{kebab}}\"\n"),
            (
                "build.gradle.kts",
                r##"plugins {
    application
    id("org.openjfx.javafxplugin") version "0.1.0"
}

repositories { mavenCentral() }

java { toolchain { languageVersion = JavaLanguageVersion.of(21) } }

javafx {
    version = "21.0.5"
    modules("javafx.controls")
}

application { mainClass = "com.example.{{snake}}.HelloApp" }
"##,
            ),
            (
                "src/main/java/com/example/{{snake}}/HelloApp.java",
                r##"package com.example.{{snake}};

import javafx.application.Application;
import javafx.scene.Scene;
import javafx.scene.control.Button;
import javafx.scene.control.Label;
import javafx.scene.layout.VBox;
import javafx.stage.Stage;

public class HelloApp extends Application {

    @Override
    public void start(Stage stage) {
        Label label = new Label("{{name}}");
        Button button = new Button("Say hello");
        button.setOnAction(e -> label.setText("Hello, {{name}}!"));
        VBox root = new VBox(12, label, button);
        root.setStyle("-fx-padding: 24;");
        stage.setTitle("{{name}}");
        stage.setScene(new Scene(root, 320, 160));
        stage.show();
    }

    public static void main(String[] args) {
        launch(args);
    }
}
"##,
            ),
        ],
        tests: &[],
        run: Some("gradle run"),
        test_run: None,
        gitignore: "build/\n.gradle/\n",
        main: "src/main/java/com/example/{{snake}}/HelloApp.java",
    },
    Starter {
        title: "Ktor Server",
        subtitle: "Kotlin · Ktor 3 · Gradle",
        language: "Kotlin",
        build: "Gradle (Kotlin DSL)",
        default_name: "ktor-server",
        files: &[
            ("settings.gradle.kts", "rootProject.name = \"{{kebab}}\"\n"),
            (
                "build.gradle.kts",
                r##"plugins {
    kotlin("jvm") version "2.1.0"
    id("io.ktor.plugin") version "3.0.3"
}

repositories { mavenCentral() }

kotlin { jvmToolchain(21) }

application { mainClass = "com.example.{{snake}}.ApplicationKt" }

dependencies {
    implementation("io.ktor:ktor-server-core")
    implementation("io.ktor:ktor-server-netty")
    implementation("ch.qos.logback:logback-classic:1.5.12")
    testImplementation("io.ktor:ktor-server-test-host")
    testImplementation(kotlin("test"))
}
"##,
            ),
            (
                "src/main/kotlin/com/example/{{snake}}/Application.kt",
                r##"package com.example.{{snake}}

import io.ktor.server.application.*
import io.ktor.server.engine.*
import io.ktor.server.netty.*
import io.ktor.server.response.*
import io.ktor.server.routing.*

fun main() {
    embeddedServer(Netty, port = 8080, module = Application::module).start(wait = true)
}

fun Application.module() {
    routing {
        get("/") { call.respondText("Hello, {{name}}!") }
    }
}
"##,
            ),
        ],
        tests: &[(
            "src/test/kotlin/com/example/{{snake}}/ApplicationTest.kt",
            r##"package com.example.{{snake}}

import io.ktor.client.request.*
import io.ktor.client.statement.*
import io.ktor.server.testing.*
import kotlin.test.Test
import kotlin.test.assertEquals

class ApplicationTest {
    @Test
    fun greets() = testApplication {
        application { module() }
        assertEquals("Hello, {{name}}!", client.get("/").bodyAsText())
    }
}
"##,
        )],
        run: Some("gradle run"),
        test_run: Some("gradle test"),
        gitignore: "build/\n.gradle/\n",
        main: "src/main/kotlin/com/example/{{snake}}/Application.kt",
    },
    Starter {
        title: "Groovy Application",
        subtitle: "Groovy 4 · Gradle · Spock",
        language: "Groovy",
        build: "Gradle (Groovy DSL)",
        default_name: "groovy-app",
        files: &[
            ("settings.gradle", "rootProject.name = '{{kebab}}'\n"),
            (
                "build.gradle",
                r##"plugins {
    id 'groovy'
    id 'application'
}

repositories { mavenCentral() }

dependencies {
    implementation 'org.apache.groovy:groovy:4.0.24'
    testImplementation 'org.spockframework:spock-core:2.3-groovy-4.0'
}

application { mainClass = 'App' }

tasks.named('test') { useJUnitPlatform() }
"##,
            ),
            (
                "src/main/groovy/App.groovy",
                r##"class App {
    static String greeting(String name) { "Hello, $name!" }

    static void main(String[] args) {
        println greeting('{{name}}')
    }
}
"##,
            ),
        ],
        tests: &[(
            "src/test/groovy/AppSpec.groovy",
            r##"import spock.lang.Specification

class AppSpec extends Specification {
    def 'greets by name'() {
        expect:
        App.greeting('Ada') == 'Hello, Ada!'
    }
}
"##,
        )],
        run: Some("gradle run"),
        test_run: Some("gradle test"),
        gitignore: "build/\n.gradle/\n",
        main: "src/main/groovy/App.groovy",
    },
    Starter {
        title: "Express API",
        subtitle: "JavaScript · Express 4 · node --test",
        language: "JavaScript",
        build: "npm",
        default_name: "express-api",
        files: &[
            (
                "package.json",
                r##"{
  "name": "{{kebab}}",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "start": "node src/server.js",
    "dev": "node --watch src/server.js",
    "test": "node --test"
  },
  "dependencies": {
    "express": "^4.21.2"
  }
}
"##,
            ),
            (
                "src/app.js",
                r##"import express from "express";

export const app = express();
app.use(express.json());

app.get("/hello", (req, res) => {
  res.json({ message: `Hello, ${req.query.name ?? "{{name}}"}!` });
});
"##,
            ),
            (
                "src/server.js",
                r##"import { app } from "./app.js";

const port = process.env.PORT ?? 3000;
app.listen(port, () => console.log(`Listening on http://localhost:${port}`));
"##,
            ),
        ],
        tests: &[(
            "test/app.test.js",
            r##"import { test } from "node:test";
import assert from "node:assert/strict";
import { app } from "../src/app.js";

test("greets by name", async () => {
  const server = app.listen(0);
  const { port } = server.address();
  const res = await fetch(`http://localhost:${port}/hello?name=Ada`);
  assert.deepEqual(await res.json(), { message: "Hello, Ada!" });
  server.close();
});
"##,
        )],
        run: None,
        test_run: Some("npm test"),
        gitignore: "node_modules/\n",
        main: "src/app.js",
    },
    Starter {
        title: "TypeScript Library",
        subtitle: "TypeScript · tsc · node --test",
        language: "TypeScript",
        build: "npm",
        default_name: "ts-lib",
        files: &[
            (
                "package.json",
                r##"{
  "name": "{{kebab}}",
  "version": "0.1.0",
  "type": "module",
  "main": "dist/index.js",
  "types": "dist/index.d.ts",
  "scripts": {
    "build": "tsc",
    "dev": "tsc --watch",
    "test": "tsc && node --test dist/"
  },
  "devDependencies": {
    "@types/node": "^22.10.0",
    "typescript": "^5.7.2"
  }
}
"##,
            ),
            (
                "tsconfig.json",
                r##"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "NodeNext",
    "moduleResolution": "NodeNext",
    "declaration": true,
    "outDir": "dist",
    "rootDir": "src",
    "strict": true
  },
  "include": ["src"]
}
"##,
            ),
            (
                "src/index.ts",
                r##"/** Greets `name`. */
export function greeting(name: string): string {
  return `Hello, ${name}!`;
}
"##,
            ),
        ],
        tests: &[(
            "src/index.test.ts",
            r##"import { test } from "node:test";
import assert from "node:assert/strict";
import { greeting } from "./index.js";

test("greets by name", () => {
  assert.equal(greeting("Ada"), "Hello, Ada!");
});
"##,
        )],
        run: None,
        test_run: Some("npm test"),
        gitignore: "node_modules/\ndist/\n",
        main: "src/index.ts",
    },
    Starter {
        title: "ASP.NET Core Web API",
        subtitle: ".NET 8 · minimal API",
        language: "C#",
        build: "dotnet",
        default_name: "WebApi",
        files: &[
            (
                "{{Pascal}}.csproj",
                r##"<Project Sdk="Microsoft.NET.Sdk.Web">
  <PropertyGroup>
    <TargetFramework>net8.0</TargetFramework>
    <Nullable>enable</Nullable>
    <ImplicitUsings>enable</ImplicitUsings>
  </PropertyGroup>
</Project>
"##,
            ),
            (
                "Program.cs",
                r##"var builder = WebApplication.CreateBuilder(args);
var app = builder.Build();

app.MapGet("/", () => "Hello, {{name}}!");
app.MapGet("/hello/{name}", (string name) => Results.Ok(new { message = $"Hello, {name}!" }));

app.Run();
"##,
            ),
            (
                "appsettings.json",
                "{\n  \"Logging\": { \"LogLevel\": { \"Default\": \"Information\" } },\n  \"AllowedHosts\": \"*\"\n}\n",
            ),
        ],
        tests: &[],
        run: Some("dotnet run"),
        test_run: None,
        gitignore: "bin/\nobj/\n",
        main: "Program.cs",
    },
    Starter {
        title: "C++ Library (CMake)",
        subtitle: "C++20 · CMake · CTest",
        language: "C++",
        build: "CMake",
        default_name: "cpp-lib",
        files: &[
            (
                "CMakeLists.txt",
                r##"cmake_minimum_required(VERSION 3.20)
project({{snake}} LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

add_library({{snake}} src/{{snake}}.cpp)
target_include_directories({{snake}} PUBLIC include)

add_executable({{snake}}_example examples/main.cpp)
target_link_libraries({{snake}}_example PRIVATE {{snake}})

if(EXISTS ${CMAKE_CURRENT_SOURCE_DIR}/tests)
  enable_testing()
  add_executable({{snake}}_tests tests/test_{{snake}}.cpp)
  target_link_libraries({{snake}}_tests PRIVATE {{snake}})
  add_test(NAME {{snake}}_tests COMMAND {{snake}}_tests)
endif()
"##,
            ),
            (
                "include/{{snake}}/{{snake}}.hpp",
                r##"#pragma once

#include <string>
#include <string_view>

namespace {{snake}} {

std::string greeting(std::string_view name);

}  // namespace {{snake}}
"##,
            ),
            (
                "src/{{snake}}.cpp",
                r##"#include "{{snake}}/{{snake}}.hpp"

namespace {{snake}} {

std::string greeting(std::string_view name) {
    return "Hello, " + std::string(name) + "!";
}

}  // namespace {{snake}}
"##,
            ),
            (
                "examples/main.cpp",
                r##"#include <iostream>

#include "{{snake}}/{{snake}}.hpp"

int main() {
    std::cout << {{snake}}::greeting("{{name}}") << '\n';
}
"##,
            ),
        ],
        tests: &[(
            "tests/test_{{snake}}.cpp",
            r##"#include <cassert>

#include "{{snake}}/{{snake}}.hpp"

int main() {
    assert({{snake}}::greeting("Ada") == "Hello, Ada!");
}
"##,
        )],
        run: Some(
            "sh -c \"cmake -S . -B build && cmake --build build && ./build/{{snake}}_example\"",
        ),
        test_run: Some(
            "sh -c \"cmake -S . -B build && cmake --build build && ctest --test-dir build\"",
        ),
        gitignore: "build/\n",
        main: "src/{{snake}}.cpp",
    },
    Starter {
        title: "Axum Web Service",
        subtitle: "Rust · Axum 0.8 · Tokio",
        language: "Rust",
        build: "Cargo",
        default_name: "axum-service",
        files: &[
            (
                "Cargo.toml",
                r##"[package]
name = "{{kebab}}"
version = "0.1.0"
edition = "2021"

[dependencies]
axum = "0.8"
tokio = { version = "1", features = ["full"] }

[dev-dependencies]
tower = { version = "0.5", features = ["util"] }
http-body-util = "0.1"
"##,
            ),
            (
                "src/lib.rs",
                r##"use axum::{extract::Path, routing::get, Router};

/// The service's routes.
pub fn app() -> Router {
    Router::new()
        .route("/", get(|| async { "Hello, {{name}}!" }))
        .route("/hello/{name}", get(hello))
}

async fn hello(Path(name): Path<String>) -> String {
    format!("Hello, {name}!")
}
"##,
            ),
            (
                "src/main.rs",
                r##"#[tokio::main]
async fn main() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.unwrap();
    println!("Listening on http://{}", listener.local_addr().unwrap());
    axum::serve(listener, {{snake}}::app()).await.unwrap();
}
"##,
            ),
        ],
        tests: &[(
            "tests/routes.rs",
            r##"use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use tower::ServiceExt;

#[tokio::test]
async fn greets_by_name() {
    let res = {{snake}}::app()
        .oneshot(Request::get("/hello/Ada").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"Hello, Ada!");
}
"##,
        )],
        run: Some("cargo run"),
        test_run: Some("cargo test"),
        gitignore: "/target\n",
        main: "src/lib.rs",
    },
    Starter {
        title: "Rust Library",
        subtitle: "Rust · Cargo · doc tests",
        language: "Rust",
        build: "Cargo",
        default_name: "rust-lib",
        files: &[
            (
                "Cargo.toml",
                "[package]\nname = \"{{kebab}}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n",
            ),
            (
                "src/lib.rs",
                r##"//! {{name}}.

/// Greets `name`.
///
/// ```
/// assert_eq!({{snake}}::greeting("Ada"), "Hello, Ada!");
/// ```
pub fn greeting(name: &str) -> String {
    format!("Hello, {name}!")
}
"##,
            ),
        ],
        tests: &[(
            "tests/greeting.rs",
            "#[test]\nfn greets_by_name() {\n    assert_eq!({{snake}}::greeting(\"Ada\"), \"Hello, Ada!\");\n}\n",
        )],
        run: Some("cargo build"),
        test_run: Some("cargo test"),
        gitignore: "/target\nCargo.lock\n",
        main: "src/lib.rs",
    },
    Starter {
        title: "FastAPI Service",
        subtitle: "Python 3.12 · FastAPI · uv",
        language: "Python",
        build: "uv",
        default_name: "fastapi-service",
        files: &[
            (
                "pyproject.toml",
                r##"[project]
name = "{{kebab}}"
version = "0.1.0"
requires-python = ">=3.12"
dependencies = ["fastapi[standard]>=0.115"]

[dependency-groups]
dev = ["pytest>=8", "httpx>=0.28"]

[tool.pytest.ini_options]
pythonpath = ["."]
"##,
            ),
            ("app/__init__.py", ""),
            (
                "app/main.py",
                r##"from fastapi import FastAPI

app = FastAPI(title="{{name}}")


@app.get("/")
def root() -> dict[str, str]:
    return {"message": "Hello, {{name}}!"}


@app.get("/hello/{name}")
def hello(name: str) -> dict[str, str]:
    return {"message": f"Hello, {name}!"}
"##,
            ),
        ],
        tests: &[(
            "tests/test_main.py",
            r##"from fastapi.testclient import TestClient

from app.main import app

client = TestClient(app)


def test_hello() -> None:
    assert client.get("/hello/Ada").json() == {"message": "Hello, Ada!"}
"##,
        )],
        run: Some("uv run fastapi dev app/main.py"),
        test_run: Some("uv run pytest"),
        gitignore: ".venv/\n__pycache__/\n",
        main: "app/main.py",
    },
    Starter {
        title: "Flask App",
        subtitle: "Python 3.12 · Flask 3 · uv",
        language: "Python",
        build: "uv",
        default_name: "flask-app",
        files: &[
            (
                "pyproject.toml",
                r##"[project]
name = "{{kebab}}"
version = "0.1.0"
requires-python = ">=3.12"
dependencies = ["flask>=3.1"]

[dependency-groups]
dev = ["pytest>=8"]

[tool.pytest.ini_options]
pythonpath = ["."]
"##,
            ),
            (
                "app.py",
                r##"from flask import Flask, render_template_string

app = Flask(__name__)

PAGE = "<h1>Hello, {{ name }}!</h1>"


@app.get("/")
def index() -> str:
    return render_template_string(PAGE, name="{{name}}")


@app.get("/hello/<name>")
def hello(name: str) -> str:
    return render_template_string(PAGE, name=name)
"##,
            ),
        ],
        tests: &[(
            "tests/test_app.py",
            r##"from app import app


def test_hello() -> None:
    res = app.test_client().get("/hello/Ada")
    assert b"Hello, Ada!" in res.data
"##,
        )],
        run: Some("uv run flask --app app run --debug"),
        test_run: Some("uv run pytest"),
        gitignore: ".venv/\n__pycache__/\n",
        main: "app.py",
    },
    Starter {
        title: "Sinatra Web App",
        subtitle: "Ruby · Sinatra 4 · Minitest",
        language: "Ruby",
        build: "Bundler",
        default_name: "sinatra-app",
        files: &[
            (
                "Gemfile",
                "source \"https://rubygems.org\"\n\ngem \"sinatra\", \"~> 4.1\"\ngem \"rackup\"\ngem \"puma\"\n\ngroup :test do\n  gem \"minitest\"\n  gem \"rack-test\"\nend\n",
            ),
            (
                "app.rb",
                r##"require "sinatra"

get "/" do
  "Hello, {{name}}!"
end

get "/hello/:name" do
  "Hello, #{params[:name]}!"
end
"##,
            ),
            (
                "config.ru",
                "require_relative \"app\"\nrun Sinatra::Application\n",
            ),
        ],
        tests: &[(
            "test/app_test.rb",
            r##"ENV["APP_ENV"] = "test"
require "minitest/autorun"
require "rack/test"
require_relative "../app"

class AppTest < Minitest::Test
  include Rack::Test::Methods

  def app = Sinatra::Application

  def test_hello
    get "/hello/Ada"
    assert_equal "Hello, Ada!", last_response.body
  end
end
"##,
        )],
        run: Some("bundle exec ruby app.rb"),
        test_run: Some("bundle exec ruby test/app_test.rb"),
        gitignore: ".bundle/\nvendor/\n",
        main: "app.rb",
    },
    Starter {
        title: "LÖVE Game",
        subtitle: "Lua · LÖVE 11",
        language: "Lua",
        build: "love",
        default_name: "love-game",
        files: &[
            (
                "conf.lua",
                "function love.conf(t)\n  t.window.title = \"{{name}}\"\n  t.window.width = 800\n  t.window.height = 600\nend\n",
            ),
            (
                "main.lua",
                r##"local player = { x = 400, y = 300, speed = 220 }

function love.update(dt)
  if love.keyboard.isDown("left") then player.x = player.x - player.speed * dt end
  if love.keyboard.isDown("right") then player.x = player.x + player.speed * dt end
  if love.keyboard.isDown("up") then player.y = player.y - player.speed * dt end
  if love.keyboard.isDown("down") then player.y = player.y + player.speed * dt end
end

function love.draw()
  love.graphics.print("{{name}} — arrow keys move", 16, 16)
  love.graphics.circle("fill", player.x, player.y, 16)
end
"##,
            ),
        ],
        tests: &[],
        run: Some("love ."),
        test_run: None,
        gitignore: "",
        main: "main.lua",
    },
    Starter {
        title: "Gin Web Service",
        subtitle: "Go 1.23 · Gin",
        language: "Go",
        build: "Go modules",
        default_name: "gin-service",
        files: &[
            (
                "go.mod",
                "module example.com/{{kebab}}\n\ngo 1.23\n\nrequire github.com/gin-gonic/gin v1.10.0\n",
            ),
            (
                "main.go",
                r##"package main

import (
	"net/http"

	"github.com/gin-gonic/gin"
)

func router() *gin.Engine {
	r := gin.Default()
	r.GET("/hello/:name", func(c *gin.Context) {
		c.JSON(http.StatusOK, gin.H{"message": "Hello, " + c.Param("name") + "!"})
	})
	return r
}

func main() {
	router().Run(":8080")
}
"##,
            ),
        ],
        tests: &[(
            "main_test.go",
            r##"package main

import (
	"net/http/httptest"
	"strings"
	"testing"
)

func TestHello(t *testing.T) {
	w := httptest.NewRecorder()
	router().ServeHTTP(w, httptest.NewRequest("GET", "/hello/Ada", nil))
	if !strings.Contains(w.Body.String(), "Hello, Ada!") {
		t.Fatalf("got %q", w.Body.String())
	}
}
"##,
        )],
        run: Some("sh -c \"go mod tidy && go run .\""),
        test_run: Some("sh -c \"go mod tidy && go test ./...\""),
        gitignore: "",
        main: "main.go",
    },
    Starter {
        title: "Cobra CLI",
        subtitle: "Go 1.23 · Cobra",
        language: "Go",
        build: "Go modules",
        default_name: "go-cli",
        files: &[
            (
                "go.mod",
                "module example.com/{{kebab}}\n\ngo 1.23\n\nrequire github.com/spf13/cobra v1.8.1\n",
            ),
            (
                "main.go",
                r##"package main

import (
	"fmt"
	"os"

	"github.com/spf13/cobra"
)

func greeting(name string) string { return "Hello, " + name + "!" }

func main() {
	var name string
	root := &cobra.Command{
		Use:   "{{kebab}}",
		Short: "{{name}} command-line tool",
		Run: func(cmd *cobra.Command, args []string) {
			fmt.Println(greeting(name))
		},
	}
	root.Flags().StringVarP(&name, "name", "n", "{{name}}", "who to greet")
	if err := root.Execute(); err != nil {
		os.Exit(1)
	}
}
"##,
            ),
        ],
        tests: &[(
            "main_test.go",
            "package main\n\nimport \"testing\"\n\nfunc TestGreeting(t *testing.T) {\n\tif got := greeting(\"Ada\"); got != \"Hello, Ada!\" {\n\t\tt.Fatalf(\"got %q\", got)\n\t}\n}\n",
        )],
        run: Some("sh -c \"go mod tidy && go run .\""),
        test_run: Some("sh -c \"go mod tidy && go test ./...\""),
        gitignore: "",
        main: "main.go",
    },
    Starter {
        title: "Flutter App",
        subtitle: "Dart 3 · Flutter · Material 3",
        language: "Dart",
        build: "flutter",
        default_name: "flutter_app",
        files: &[
            (
                "pubspec.yaml",
                r##"name: {{snake}}
description: A Flutter app.
publish_to: none
version: 0.1.0

environment:
  sdk: ^3.5.0

dependencies:
  flutter:
    sdk: flutter

dev_dependencies:
  flutter_test:
    sdk: flutter

flutter:
  uses-material-design: true
"##,
            ),
            (
                "lib/main.dart",
                r##"import 'package:flutter/material.dart';

void main() => runApp(const App());

class App extends StatelessWidget {
  const App({super.key});

  @override
  Widget build(BuildContext context) => MaterialApp(
        title: '{{name}}',
        theme: ThemeData(colorSchemeSeed: Colors.indigo, useMaterial3: true),
        home: const Counter(),
      );
}

class Counter extends StatefulWidget {
  const Counter({super.key});

  @override
  State<Counter> createState() => _CounterState();
}

class _CounterState extends State<Counter> {
  int _count = 0;

  @override
  Widget build(BuildContext context) => Scaffold(
        appBar: AppBar(title: const Text('{{name}}')),
        body: Center(child: Text('$_count', style: Theme.of(context).textTheme.displayMedium)),
        floatingActionButton: FloatingActionButton(
          onPressed: () => setState(() => _count++),
          child: const Icon(Icons.add),
        ),
      );
}
"##,
            ),
            (
                "README.md",
                "# {{name}}\n\nRun `flutter create .` once to add the platform folders, then Run.\n",
            ),
        ],
        tests: &[(
            "test/widget_test.dart",
            r##"import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:{{snake}}/main.dart';

void main() {
  testWidgets('counts taps', (tester) async {
    await tester.pumpWidget(const App());
    await tester.tap(find.byIcon(Icons.add));
    await tester.pump();
    expect(find.text('1'), findsOneWidget);
  });
}
"##,
        )],
        run: Some("flutter run"),
        test_run: Some("flutter test"),
        gitignore: ".dart_tool/\nbuild/\n.flutter-plugins*\n",
        main: "lib/main.dart",
    },
    Starter {
        title: "SwiftUI App",
        subtitle: "Swift 5.9 · SwiftUI · macOS 13",
        language: "Swift",
        build: "SwiftPM",
        default_name: "SwiftUIApp",
        files: &[
            (
                "Package.swift",
                r##"// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "{{Pascal}}",
    platforms: [.macOS(.v13)],
    targets: [
        .executableTarget(name: "{{Pascal}}", path: "Sources/{{Pascal}}")
    ]
)
"##,
            ),
            (
                "Sources/{{Pascal}}/{{Pascal}}App.swift",
                r##"import SwiftUI

@main
struct {{Pascal}}App: App {
    var body: some Scene {
        WindowGroup { ContentView() }
    }
}

struct ContentView: View {
    @State private var count = 0

    var body: some View {
        VStack(spacing: 16) {
            Text("{{name}}").font(.title)
            Button("Tapped \(count) times") { count += 1 }
        }
        .padding(32)
    }
}
"##,
            ),
        ],
        tests: &[],
        run: Some("swift run"),
        test_run: None,
        gitignore: ".build/\n.swiftpm/\n",
        main: "Sources/{{Pascal}}/{{Pascal}}App.swift",
    },
    Starter {
        title: "Docker Compose Stack",
        subtitle: "Dockerfile · Compose · nginx",
        language: "Dockerfile",
        build: "Docker Compose",
        default_name: "compose-stack",
        files: &[
            (
                "Dockerfile",
                "FROM nginx:1.27-alpine\nCOPY site/ /usr/share/nginx/html/\nEXPOSE 80\n",
            ),
            (
                "compose.yaml",
                r##"services:
  web:
    build: .
    ports:
      - "8080:80"
    restart: unless-stopped
"##,
            ),
            (
                "site/index.html",
                "<!doctype html>\n<html lang=\"en\">\n  <head><meta charset=\"UTF-8\" /><title>{{name}}</title></head>\n  <body><h1>Hello from {{name}}!</h1></body>\n</html>\n",
            ),
            (
                "README.md",
                "# {{name}}\n\n`docker compose up --build`, then open http://localhost:8080.\n",
            ),
        ],
        tests: &[],
        run: Some("docker compose up --build"),
        test_run: None,
        gitignore: "",
        main: "compose.yaml",
    },
    Starter {
        title: "Terraform Module",
        subtitle: "Terraform 1.6+ · terraform test",
        language: "Terraform",
        build: "terraform",
        default_name: "tf-module",
        files: &[
            (
                "versions.tf",
                "terraform {\n  required_version = \">= 1.6\"\n  required_providers {\n    local = {\n      source  = \"hashicorp/local\"\n      version = \"~> 2.5\"\n    }\n  }\n}\n",
            ),
            (
                "variables.tf",
                "variable \"name\" {\n  description = \"Who to greet.\"\n  type        = string\n  default     = \"{{name}}\"\n}\n",
            ),
            (
                "main.tf",
                r##"resource "local_file" "greeting" {
  filename = "${path.module}/out/greeting.txt"
  content  = "Hello, ${var.name}!\n"
}
"##,
            ),
            (
                "outputs.tf",
                "output \"greeting\" {\n  value = local_file.greeting.content\n}\n",
            ),
        ],
        tests: &[(
            "tests/greeting.tftest.hcl",
            r##"variables {
  name = "Ada"
}

run "greets_by_name" {
  command = plan
  assert {
    condition     = local_file.greeting.content == "Hello, Ada!\n"
    error_message = "wrong greeting"
  }
}
"##,
        )],
        run: Some("sh -c \"terraform init -input=false && terraform plan\""),
        test_run: Some("sh -c \"terraform init -input=false && terraform test\""),
        gitignore: ".terraform/\n*.tfstate*\nout/\n",
        main: "main.tf",
    },
    Starter {
        title: "Ansible Playbook",
        subtitle: "YAML · Ansible · local inventory",
        language: "YAML",
        build: "ansible",
        default_name: "playbook",
        files: &[
            (
                "inventory.ini",
                "[local]\nlocalhost ansible_connection=local\n",
            ),
            (
                "playbook.yml",
                r##"- name: {{name}}
  hosts: local
  gather_facts: false
  tasks:
    - name: Say hello
      ansible.builtin.debug:
        msg: "Hello, {{name}}!"
"##,
            ),
        ],
        tests: &[],
        run: Some("ansible-playbook -i inventory.ini playbook.yml --check"),
        test_run: None,
        gitignore: "*.retry\n",
        main: "playbook.yml",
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
        for s in STARTERS.iter() {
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
