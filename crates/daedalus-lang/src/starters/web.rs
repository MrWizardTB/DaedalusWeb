//! Web starters (the Web edition): Vite variants, meta-frameworks, styles,
//! web components and a browser extension. npm ones carry no run command:
//! the IDE detects the `dev` script.

use super::Starter;

const GITIGNORE: &str = "node_modules/\ndist/\n.DS_Store\n";

pub static STARTERS: &[Starter] = &[
    Starter {
        title: "Vanilla TypeScript (Vite)",
        subtitle: "TypeScript · Vite · no framework",
        language: "TypeScript",
        build: "Vite",
        default_name: "vite-ts",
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
  "devDependencies": {
    "typescript": "^5.6.2",
    "vite": "^5.4.8"
  }
}
"##,
            ),
            (
                "index.html",
                r##"<!doctype html>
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
"##,
            ),
            (
                "src/main.ts",
                r##"import './style.css';

const app = document.querySelector<HTMLDivElement>('#app')!;
let count = 0;
app.innerHTML = `<h1>{{name}}</h1><button id="counter">count is 0</button>`;
const button = app.querySelector<HTMLButtonElement>('#counter')!;
button.addEventListener('click', () => {
  count += 1;
  button.textContent = `count is ${count}`;
});
"##,
            ),
            (
                "src/style.css",
                "body { font-family: system-ui, sans-serif; display: grid; place-items: center; min-height: 100vh; margin: 0; }\nbutton { font: inherit; padding: 0.5rem 1rem; }\n",
            ),
            (
                "tsconfig.json",
                r##"{
  "compilerOptions": {
    "target": "ES2020",
    "module": "ESNext",
    "lib": ["ES2020", "DOM", "DOM.Iterable"],
    "moduleResolution": "bundler",
    "strict": true,
    "noEmit": true,
    "isolatedModules": true,
    "skipLibCheck": true
  },
  "include": ["src"]
}
"##,
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: GITIGNORE,
        main: "src/main.ts",
    },
    Starter {
        title: "Solid (Vite)",
        subtitle: "TypeScript · SolidJS · Vite",
        language: "TypeScript",
        build: "Vite",
        default_name: "solid-app",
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
    "solid-js": "^1.9.2"
  },
  "devDependencies": {
    "typescript": "^5.6.2",
    "vite": "^5.4.8",
    "vite-plugin-solid": "^2.10.2"
  }
}
"##,
            ),
            (
                "vite.config.ts",
                "import { defineConfig } from 'vite';\nimport solid from 'vite-plugin-solid';\n\nexport default defineConfig({ plugins: [solid()] });\n",
            ),
            (
                "index.html",
                r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{name}}</title>
  </head>
  <body>
    <div id="root"></div>
    <script type="module" src="/src/index.tsx"></script>
  </body>
</html>
"##,
            ),
            (
                "src/index.tsx",
                "import { render } from 'solid-js/web';\nimport App from './App';\n\nrender(() => <App />, document.getElementById('root')!);\n",
            ),
            (
                "src/App.tsx",
                r##"import { createSignal } from 'solid-js';

export default function App() {
  const [count, setCount] = createSignal(0);
  return (
    <main>
      <h1>{{name}}</h1>
      <button onClick={() => setCount(count() + 1)}>count is {count()}</button>
    </main>
  );
}
"##,
            ),
            (
                "tsconfig.json",
                r##"{
  "compilerOptions": {
    "target": "ESNext",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "jsx": "preserve",
    "jsxImportSource": "solid-js",
    "strict": true,
    "noEmit": true,
    "isolatedModules": true,
    "skipLibCheck": true
  },
  "include": ["src"]
}
"##,
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: GITIGNORE,
        main: "src/App.tsx",
    },
    Starter {
        title: "Lit Web Components",
        subtitle: "TypeScript · Lit · Vite",
        language: "TypeScript",
        build: "Vite",
        default_name: "lit-components",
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
    "lit": "^3.2.0"
  },
  "devDependencies": {
    "typescript": "^5.6.2",
    "vite": "^5.4.8"
  }
}
"##,
            ),
            (
                "index.html",
                r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{name}}</title>
    <script type="module" src="/src/my-greeting.ts"></script>
  </head>
  <body>
    <my-greeting name="{{name}}"></my-greeting>
  </body>
</html>
"##,
            ),
            (
                "src/my-greeting.ts",
                r##"import { LitElement, css, html } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';

@customElement('my-greeting')
export class MyGreeting extends LitElement {
  static styles = css`
    :host { display: block; font-family: system-ui, sans-serif; padding: 1rem; }
  `;

  @property() name = 'World';
  @state() private count = 0;

  render() {
    return html`
      <h1>Hello, ${this.name}!</h1>
      <button @click=${() => this.count++}>count is ${this.count}</button>
    `;
  }
}

declare global {
  interface HTMLElementTagNameMap {
    'my-greeting': MyGreeting;
  }
}
"##,
            ),
            (
                "tsconfig.json",
                r##"{
  "compilerOptions": {
    "target": "ES2021",
    "module": "ESNext",
    "lib": ["ES2021", "DOM", "DOM.Iterable"],
    "moduleResolution": "bundler",
    "experimentalDecorators": true,
    "useDefineForClassFields": false,
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true
  },
  "include": ["src"]
}
"##,
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: GITIGNORE,
        main: "src/my-greeting.ts",
    },
    Starter {
        title: "Next.js App",
        subtitle: "TypeScript · React · App Router",
        language: "TypeScript",
        build: "npm",
        default_name: "next-app",
        files: &[
            (
                "package.json",
                r##"{
  "name": "{{kebab}}",
  "private": true,
  "version": "0.1.0",
  "scripts": {
    "dev": "next dev",
    "build": "next build",
    "start": "next start"
  },
  "dependencies": {
    "next": "^14.2.14",
    "react": "^18.3.1",
    "react-dom": "^18.3.1"
  },
  "devDependencies": {
    "@types/node": "^20.16.10",
    "@types/react": "^18.3.11",
    "@types/react-dom": "^18.3.0",
    "typescript": "^5.6.2"
  }
}
"##,
            ),
            (
                "next.config.mjs",
                "/** @type {import('next').NextConfig} */\nconst nextConfig = {};\n\nexport default nextConfig;\n",
            ),
            (
                "app/layout.tsx",
                r##"import type { ReactNode } from 'react';
import './globals.css';

export const metadata = { title: '{{name}}' };

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
"##,
            ),
            (
                "app/page.tsx",
                "export default function Home() {\n  return (\n    <main>\n      <h1>Hello from {{name}}!</h1>\n      <p>Edit <code>app/page.tsx</code> and save.</p>\n    </main>\n  );\n}\n",
            ),
            (
                "app/globals.css",
                "body { font-family: system-ui, sans-serif; margin: 0; }\nmain { padding: 4rem 2rem; max-width: 48rem; margin: auto; }\n",
            ),
            (
                "tsconfig.json",
                r##"{
  "compilerOptions": {
    "target": "ES2017",
    "lib": ["dom", "dom.iterable", "esnext"],
    "allowJs": true,
    "skipLibCheck": true,
    "strict": true,
    "noEmit": true,
    "esModuleInterop": true,
    "module": "esnext",
    "moduleResolution": "bundler",
    "resolveJsonModule": true,
    "isolatedModules": true,
    "jsx": "preserve",
    "incremental": true,
    "plugins": [{ "name": "next" }]
  },
  "include": ["next-env.d.ts", "**/*.ts", "**/*.tsx", ".next/types/**/*.ts"],
  "exclude": ["node_modules"]
}
"##,
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: "node_modules/\n.next/\nout/\nnext-env.d.ts\n",
        main: "app/page.tsx",
    },
    Starter {
        title: "Nuxt App",
        subtitle: "Vue · Nuxt 3",
        language: "Vue",
        build: "npm",
        default_name: "nuxt-app",
        files: &[
            (
                "package.json",
                r##"{
  "name": "{{kebab}}",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "nuxt dev",
    "build": "nuxt build",
    "preview": "nuxt preview",
    "postinstall": "nuxt prepare"
  },
  "dependencies": {
    "nuxt": "^3.13.2",
    "vue": "^3.5.11"
  }
}
"##,
            ),
            (
                "nuxt.config.ts",
                "export default defineNuxtConfig({\n  compatibilityDate: '2024-10-01',\n  devtools: { enabled: true },\n});\n",
            ),
            (
                "app.vue",
                r##"<script setup lang="ts">
const count = ref(0);
</script>

<template>
  <main>
    <h1>Hello from {{name}}!</h1>
    <button @click="count++">count is {{ count }}</button>
  </main>
</template>
"##,
            ),
            (
                "tsconfig.json",
                "{\n  \"extends\": \"./.nuxt/tsconfig.json\"\n}\n",
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: "node_modules/\n.nuxt/\n.output/\ndist/\n",
        main: "app.vue",
    },
    Starter {
        title: "SvelteKit App",
        subtitle: "Svelte · SvelteKit · Vite",
        language: "Svelte",
        build: "Vite",
        default_name: "sveltekit-app",
        files: &[
            (
                "package.json",
                r##"{
  "name": "{{kebab}}",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "vite dev",
    "build": "vite build",
    "preview": "vite preview"
  },
  "devDependencies": {
    "@sveltejs/adapter-auto": "^3.2.5",
    "@sveltejs/kit": "^2.6.4",
    "@sveltejs/vite-plugin-svelte": "^4.0.0",
    "svelte": "^5.0.0",
    "vite": "^5.4.8"
  }
}
"##,
            ),
            (
                "svelte.config.js",
                "import adapter from '@sveltejs/adapter-auto';\n\n/** @type {import('@sveltejs/kit').Config} */\nexport default { kit: { adapter: adapter() } };\n",
            ),
            (
                "vite.config.js",
                "import { sveltekit } from '@sveltejs/kit/vite';\nimport { defineConfig } from 'vite';\n\nexport default defineConfig({ plugins: [sveltekit()] });\n",
            ),
            (
                "src/app.html",
                r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    %sveltekit.head%
  </head>
  <body data-sveltekit-preload-data="hover">
    <div style="display: contents">%sveltekit.body%</div>
  </body>
</html>
"##,
            ),
            (
                "src/routes/+page.svelte",
                r##"<script>
  let count = $state(0);
</script>

<svelte:head><title>{{name}}</title></svelte:head>

<h1>Hello from {{name}}!</h1>
<button onclick={() => count++}>count is {count}</button>
"##,
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: "node_modules/\n.svelte-kit/\nbuild/\n",
        main: "src/routes/+page.svelte",
    },
    Starter {
        title: "Astro Site",
        subtitle: "JavaScript · Astro 4 · content site",
        language: "JavaScript",
        build: "npm",
        default_name: "astro-site",
        files: &[
            (
                "package.json",
                r##"{
  "name": "{{kebab}}",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "astro dev",
    "build": "astro build",
    "preview": "astro preview"
  },
  "dependencies": {
    "astro": "^4.15.11"
  }
}
"##,
            ),
            (
                "astro.config.mjs",
                "import { defineConfig } from 'astro/config';\n\nexport default defineConfig({});\n",
            ),
            (
                "src/layouts/Base.astro",
                r##"---
const { title } = Astro.props;
---
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>{title}</title>
  </head>
  <body>
    <slot />
  </body>
</html>
"##,
            ),
            (
                "src/pages/index.astro",
                r##"---
import Base from '../layouts/Base.astro';
const pages = ['Home', 'About', 'Blog'];
---
<Base title="{{name}}">
  <h1>Hello from {{name}}!</h1>
  <ul>{pages.map((p) => <li>{p}</li>)}</ul>
</Base>
"##,
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: "node_modules/\ndist/\n.astro/\n",
        main: "src/pages/index.astro",
    },
    Starter {
        title: "Tailwind CSS Site",
        subtitle: "HTML · Tailwind CSS 3 · Vite",
        language: "CSS",
        build: "Vite",
        default_name: "tailwind-site",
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
    "autoprefixer": "^10.4.20",
    "postcss": "^8.4.47",
    "tailwindcss": "^3.4.13",
    "vite": "^5.4.8"
  }
}
"##,
            ),
            (
                "tailwind.config.js",
                "/** @type {import('tailwindcss').Config} */\nexport default {\n  content: ['./index.html', './src/**/*.{js,ts}'],\n  theme: { extend: {} },\n  plugins: [],\n};\n",
            ),
            (
                "postcss.config.js",
                "export default {\n  plugins: { tailwindcss: {}, autoprefixer: {} },\n};\n",
            ),
            (
                "src/style.css",
                "@tailwind base;\n@tailwind components;\n@tailwind utilities;\n",
            ),
            ("src/main.js", "import './style.css';\n"),
            (
                "index.html",
                r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{name}}</title>
    <script type="module" src="/src/main.js"></script>
  </head>
  <body class="min-h-screen grid place-items-center bg-slate-900 text-slate-100">
    <main class="text-center space-y-4">
      <h1 class="text-4xl font-bold">Hello from {{name}}!</h1>
      <p class="text-slate-400">Edit <code>index.html</code>; classes come from Tailwind.</p>
    </main>
  </body>
</html>
"##,
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: GITIGNORE,
        main: "index.html",
    },
    Starter {
        title: "SCSS Website",
        subtitle: "SCSS · partials & variables · Vite",
        language: "SCSS",
        build: "Vite",
        default_name: "scss-site",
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
    "sass": "^1.79.4",
    "vite": "^5.4.8"
  }
}
"##,
            ),
            (
                "index.html",
                r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{name}}</title>
    <script type="module" src="/src/main.js"></script>
  </head>
  <body>
    <header class="site-header"><h1>{{name}}</h1></header>
    <main class="card">
      <p>Styles live in <code>src/styles/</code>.</p>
      <a class="button" href="#">A button</a>
    </main>
  </body>
</html>
"##,
            ),
            ("src/main.js", "import './styles/main.scss';\n"),
            (
                "src/styles/_variables.scss",
                "$accent: #5b7bff;\n$bg: #f6f7fb;\n$radius: 8px;\n",
            ),
            (
                "src/styles/_mixins.scss",
                "@use 'variables' as *;\n\n@mixin card {\n  background: #fff;\n  border-radius: $radius;\n  box-shadow: 0 2px 12px rgb(0 0 0 / 8%);\n}\n",
            ),
            (
                "src/styles/main.scss",
                r##"@use 'variables' as *;
@use 'mixins' as *;

body {
  margin: 0;
  font-family: system-ui, sans-serif;
  background: $bg;
}

.site-header {
  padding: 1rem 2rem;
  background: $accent;
  color: #fff;
}

.card {
  @include card;
  max-width: 40rem;
  margin: 2rem auto;
  padding: 2rem;
}

.button {
  display: inline-block;
  padding: 0.5rem 1rem;
  border-radius: $radius;
  background: $accent;
  color: #fff;
  text-decoration: none;

  &:hover {
    background: darken($accent, 8%);
  }
}
"##,
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: GITIGNORE,
        main: "src/styles/main.scss",
    },
    Starter {
        title: "Less Website",
        subtitle: "Less · variables & mixins · Vite",
        language: "Less",
        build: "Vite",
        default_name: "less-site",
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
    "less": "^4.2.0",
    "vite": "^5.4.8"
  }
}
"##,
            ),
            (
                "index.html",
                r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{name}}</title>
    <script type="module" src="/src/main.js"></script>
  </head>
  <body>
    <main class="card">
      <h1>{{name}}</h1>
      <p>Styles live in <code>src/styles/main.less</code>.</p>
    </main>
  </body>
</html>
"##,
            ),
            ("src/main.js", "import './styles/main.less';\n"),
            (
                "src/styles/main.less",
                r##"@accent: #5b7bff;
@radius: 8px;

.rounded(@r: @radius) {
  border-radius: @r;
}

body {
  margin: 0;
  font-family: system-ui, sans-serif;
  background: #f6f7fb;
}

.card {
  .rounded();
  max-width: 40rem;
  margin: 2rem auto;
  padding: 2rem;
  background: #fff;
  border-top: 4px solid @accent;

  h1 {
    color: @accent;
  }
}
"##,
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: GITIGNORE,
        main: "src/styles/main.less",
    },
    Starter {
        title: "Browser Extension",
        subtitle: "JavaScript · Manifest V3 · Chrome & Firefox",
        language: "JavaScript",
        build: "npm",
        default_name: "browser-extension",
        files: &[
            (
                "package.json",
                r##"{
  "name": "{{kebab}}",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "start": "web-ext run --source-dir src",
    "build": "web-ext build --source-dir src --overwrite-dest"
  },
  "devDependencies": {
    "web-ext": "^8.3.0"
  }
}
"##,
            ),
            (
                "src/manifest.json",
                r##"{
  "manifest_version": 3,
  "name": "{{name}}",
  "version": "0.1.0",
  "description": "A browser extension made with Daedalus.",
  "action": { "default_popup": "popup.html", "default_title": "{{name}}" },
  "background": { "service_worker": "background.js", "scripts": ["background.js"] },
  "permissions": ["storage"]
}
"##,
            ),
            (
                "src/popup.html",
                r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <style>body { font-family: system-ui, sans-serif; width: 220px; padding: 12px; }</style>
  </head>
  <body>
    <h1>{{name}}</h1>
    <button id="count">Clicked 0 times</button>
    <script src="popup.js"></script>
  </body>
</html>
"##,
            ),
            (
                "src/popup.js",
                r##"const button = document.getElementById('count');
chrome.storage.local.get({ clicks: 0 }).then(({ clicks }) => show(clicks));
button.addEventListener('click', async () => {
  const { clicks } = await chrome.storage.local.get({ clicks: 0 });
  await chrome.storage.local.set({ clicks: clicks + 1 });
  show(clicks + 1);
});

function show(n) {
  button.textContent = `Clicked ${n} times`;
}
"##,
            ),
            (
                "src/background.js",
                "chrome.runtime.onInstalled.addListener(() => {\n  console.log('{{name}} installed');\n});\n",
            ),
        ],
        tests: &[],
        run: None,
        test_run: None,
        gitignore: "node_modules/\nweb-ext-artifacts/\n",
        main: "src/popup.js",
    },
];
