//! DevOps & Data starters (the DevOps and Data editions): shell tools,
//! containers, Kubernetes, CI, and SQL databases.

use super::Starter;

pub static STARTERS: &[Starter] = &[
    Starter {
        title: "Bash CLI Tool",
        subtitle: "Shell Script · strict mode · bats tests",
        language: "Shell Script",
        build: "None",
        default_name: "bash-tool",
        files: &[(
            "bin/{{kebab}}",
            r##"#!/usr/bin/env bash
# {{name}}: a command-line tool.
set -euo pipefail

usage() {
    cat <<EOF
Usage: {{kebab}} [-s] [NAME]
  -s    shout
  -h    show this help
EOF
}

greeting() { printf 'Hello, %s!\n' "${1:-World}"; }

main() {
    local shout=0
    while getopts "sh" opt; do
        case $opt in
            s) shout=1 ;;
            h) usage; return 0 ;;
            *) usage >&2; return 2 ;;
        esac
    done
    shift $((OPTIND - 1))
    if ((shout)); then greeting "${1:-World}" | tr '[:lower:]' '[:upper:]'; else greeting "${1:-World}"; fi
}

[[ ${BASH_SOURCE[0]} == "$0" ]] && main "$@"
"##,
        )],
        tests: &[(
            "test/{{kebab}}.bats",
            "#!/usr/bin/env bats\n\n@test \"greets by name\" {\n  run bash bin/{{kebab}} Ada\n  [ \"$status\" -eq 0 ]\n  [ \"$output\" = \"Hello, Ada!\" ]\n}\n\n@test \"shouts\" {\n  run bash bin/{{kebab}} -s Ada\n  [ \"$output\" = \"HELLO, ADA!\" ]\n}\n",
        )],
        run: Some("bash bin/{{kebab}} {{kebab}}"),
        test_run: Some("bats test"),
        gitignore: "",
        main: "bin/{{kebab}}",
    },
    Starter {
        title: "Dockerfile (Multi-stage)",
        subtitle: "Dockerfile · build stage + slim runtime",
        language: "Dockerfile",
        build: "Docker",
        default_name: "docker-app",
        files: &[
            (
                "Dockerfile",
                r##"# syntax=docker/dockerfile:1

# Build: install dependencies and produce the app.
FROM node:20-alpine AS build
WORKDIR /app
COPY package.json ./
RUN npm install --omit=dev
COPY server.js ./

# Runtime: only what the app needs, as a non-root user.
FROM node:20-alpine
WORKDIR /app
ENV NODE_ENV=production
COPY --from=build /app ./
USER node
EXPOSE 3000
HEALTHCHECK CMD wget -qO- http://localhost:3000/ || exit 1
CMD ["node", "server.js"]
"##,
            ),
            (".dockerignore", "node_modules\n.git\nDockerfile\n"),
            (
                "package.json",
                "{\n  \"name\": \"{{kebab}}\",\n  \"version\": \"0.1.0\",\n  \"private\": true\n}\n",
            ),
            (
                "server.js",
                "const http = require('node:http');\n\nhttp\n  .createServer((_req, res) => res.end('Hello from {{name}}!\\n'))\n  .listen(3000, () => console.log('Listening on :3000'));\n",
            ),
        ],
        tests: &[],
        run: Some(
            "sh -c \"docker build -t {{kebab}} . && docker run --rm -p 3000:3000 {{kebab}}\"",
        ),
        test_run: None,
        gitignore: "node_modules/\n",
        main: "Dockerfile",
    },
    Starter {
        title: "Kubernetes Manifests",
        subtitle: "YAML · Deployment + Service · Kustomize",
        language: "YAML",
        build: "kubectl",
        default_name: "k8s-app",
        files: &[
            (
                "k8s/deployment.yaml",
                r##"apiVersion: apps/v1
kind: Deployment
metadata:
  name: {{kebab}}
  labels:
    app: {{kebab}}
spec:
  replicas: 2
  selector:
    matchLabels:
      app: {{kebab}}
  template:
    metadata:
      labels:
        app: {{kebab}}
    spec:
      containers:
        - name: web
          image: nginx:1.27-alpine
          ports:
            - containerPort: 80
          resources:
            requests: { cpu: 50m, memory: 64Mi }
            limits: { cpu: 250m, memory: 128Mi }
          readinessProbe:
            httpGet: { path: /, port: 80 }
"##,
            ),
            (
                "k8s/service.yaml",
                "apiVersion: v1\nkind: Service\nmetadata:\n  name: {{kebab}}\nspec:\n  selector:\n    app: {{kebab}}\n  ports:\n    - port: 80\n      targetPort: 80\n",
            ),
            (
                "k8s/kustomization.yaml",
                "apiVersion: kustomize.config.k8s.io/v1beta1\nkind: Kustomization\nresources:\n  - deployment.yaml\n  - service.yaml\n",
            ),
        ],
        tests: &[],
        run: Some("kubectl apply --dry-run=client -k k8s"),
        test_run: None,
        gitignore: "",
        main: "k8s/deployment.yaml",
    },
    Starter {
        title: "Helm Chart",
        subtitle: "YAML · Helm 3 chart",
        language: "YAML",
        build: "Helm",
        default_name: "helm-chart",
        files: &[
            (
                "Chart.yaml",
                "apiVersion: v2\nname: {{kebab}}\ndescription: {{name}}, a Helm chart.\ntype: application\nversion: 0.1.0\nappVersion: \"1.0.0\"\n",
            ),
            (
                "values.yaml",
                "replicaCount: 1\n\nimage:\n  repository: nginx\n  tag: 1.27-alpine\n\nservice:\n  port: 80\n",
            ),
            (
                "templates/_helpers.tpl",
                "{{/* The chart's full name. */}}\n{{- define \"chart.fullname\" -}}\n{{- printf \"%s-%s\" .Release.Name .Chart.Name | trunc 63 | trimSuffix \"-\" -}}\n{{- end -}}\n",
            ),
            (
                "templates/deployment.yaml",
                r##"apiVersion: apps/v1
kind: Deployment
metadata:
  name: {{ include "chart.fullname" . }}
spec:
  replicas: {{ .Values.replicaCount }}
  selector:
    matchLabels:
      app: {{ include "chart.fullname" . }}
  template:
    metadata:
      labels:
        app: {{ include "chart.fullname" . }}
    spec:
      containers:
        - name: web
          image: "{{ .Values.image.repository }}:{{ .Values.image.tag }}"
          ports:
            - containerPort: 80
"##,
            ),
            (
                "templates/service.yaml",
                "apiVersion: v1\nkind: Service\nmetadata:\n  name: {{ include \"chart.fullname\" . }}\nspec:\n  selector:\n    app: {{ include \"chart.fullname\" . }}\n  ports:\n    - port: {{ .Values.service.port }}\n      targetPort: 80\n",
            ),
        ],
        tests: &[],
        run: Some("sh -c \"helm lint . && helm template demo .\""),
        test_run: None,
        gitignore: "*.tgz\n",
        main: "values.yaml",
    },
    Starter {
        title: "GitHub Actions CI",
        subtitle: "YAML · workflow with lint, test & matrix",
        language: "YAML",
        build: "None",
        default_name: "ci-workflows",
        files: &[
            (
                ".github/workflows/ci.yml",
                r##"name: CI

on:
  push:
    branches: [main]
  pull_request:

jobs:
  test:
    strategy:
      matrix:
        os: [ubuntu-latest, macos-latest, windows-latest]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - name: Show the toolchain
        run: echo "Running on ${{ runner.os }}"
      - name: Test
        run: echo "Replace with your test command"
"##,
            ),
            (
                ".github/dependabot.yml",
                "version: 2\nupdates:\n  - package-ecosystem: github-actions\n    directory: /\n    schedule:\n      interval: weekly\n",
            ),
            (
                "README.md",
                "# {{name}}\n\nCI runs `.github/workflows/ci.yml` on every push and pull request.\n",
            ),
        ],
        tests: &[],
        run: Some(
            "sh -c \"command -v actionlint >/dev/null && actionlint || echo 'Install actionlint to check workflows locally'\"",
        ),
        test_run: None,
        gitignore: "",
        main: ".github/workflows/ci.yml",
    },
    Starter {
        title: "SQLite Database",
        subtitle: "SQL · schema, seed data & queries",
        language: "SQL",
        build: "sqlite3",
        default_name: "sqlite-db",
        files: &[
            (
                "schema.sql",
                r##"-- {{name}}: tables.
PRAGMA foreign_keys = ON;

DROP TABLE IF EXISTS orders;
DROP TABLE IF EXISTS customers;

CREATE TABLE customers (
    id    INTEGER PRIMARY KEY,
    name  TEXT NOT NULL,
    email TEXT NOT NULL UNIQUE
);

CREATE TABLE orders (
    id          INTEGER PRIMARY KEY,
    customer_id INTEGER NOT NULL REFERENCES customers(id),
    total_cents INTEGER NOT NULL CHECK (total_cents >= 0),
    created_at  TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX orders_customer ON orders(customer_id);
"##,
            ),
            (
                "seed.sql",
                "INSERT INTO customers (id, name, email) VALUES\n    (1, 'Ada', 'ada@example.com'),\n    (2, 'Linus', 'linus@example.com');\n\nINSERT INTO orders (customer_id, total_cents) VALUES\n    (1, 1250), (1, 990), (2, 4200);\n",
            ),
            (
                "queries.sql",
                ".headers on\n.mode column\n\n-- Revenue per customer.\nSELECT c.name, COUNT(o.id) AS orders, SUM(o.total_cents) / 100.0 AS revenue\nFROM customers c\nLEFT JOIN orders o ON o.customer_id = c.id\nGROUP BY c.id\nORDER BY revenue DESC;\n",
            ),
            (
                "build.sql",
                ".read schema.sql\n.read seed.sql\n.read queries.sql\n",
            ),
        ],
        tests: &[],
        run: Some("sqlite3 {{snake}}.db \".read build.sql\""),
        test_run: None,
        gitignore: "*.db\n",
        main: "schema.sql",
    },
    Starter {
        title: "PostgreSQL Database",
        subtitle: "SQL · schema, seed & views · psql",
        language: "SQL",
        build: "psql",
        default_name: "postgres-db",
        files: &[
            (
                "schema.sql",
                r##"-- {{name}}: tables (PostgreSQL).
DROP TABLE IF EXISTS orders, customers CASCADE;

CREATE TABLE customers (
    id    bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name  text NOT NULL,
    email text NOT NULL UNIQUE
);

CREATE TABLE orders (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    customer_id bigint NOT NULL REFERENCES customers(id),
    total       numeric(10, 2) NOT NULL CHECK (total >= 0),
    created_at  timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX orders_customer ON orders(customer_id);

CREATE OR REPLACE VIEW customer_revenue AS
SELECT c.name, count(o.id) AS orders, coalesce(sum(o.total), 0) AS revenue
FROM customers c
LEFT JOIN orders o ON o.customer_id = c.id
GROUP BY c.id;
"##,
            ),
            (
                "seed.sql",
                "INSERT INTO customers (name, email) VALUES\n    ('Ada', 'ada@example.com'),\n    ('Linus', 'linus@example.com');\n\nINSERT INTO orders (customer_id, total) VALUES (1, 12.50), (1, 9.90), (2, 42.00);\n",
            ),
            (
                "README.md",
                "# {{name}}\n\nCreate the database once: `createdb {{snake}}`. The run configuration loads\n`schema.sql` and `seed.sql` and shows `customer_revenue`. Connect from the\nDatabase window to browse it.\n",
            ),
        ],
        tests: &[],
        run: Some(
            "psql -v ON_ERROR_STOP=1 -d {{snake}} -f schema.sql -f seed.sql -c \"SELECT * FROM customer_revenue\"",
        ),
        test_run: None,
        gitignore: "",
        main: "schema.sql",
    },
    Starter {
        title: "MySQL Database",
        subtitle: "SQL · schema, seed & stored procedure",
        language: "SQL",
        build: "mysql",
        default_name: "mysql-db",
        files: &[
            (
                "schema.sql",
                r##"-- {{name}}: tables (MySQL 8).
CREATE DATABASE IF NOT EXISTS {{snake}};
USE {{snake}};

DROP TABLE IF EXISTS orders;
DROP TABLE IF EXISTS customers;

CREATE TABLE customers (
    id    BIGINT AUTO_INCREMENT PRIMARY KEY,
    name  VARCHAR(100) NOT NULL,
    email VARCHAR(255) NOT NULL UNIQUE
) ENGINE=InnoDB;

CREATE TABLE orders (
    id          BIGINT AUTO_INCREMENT PRIMARY KEY,
    customer_id BIGINT NOT NULL,
    total       DECIMAL(10, 2) NOT NULL,
    created_at  TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (customer_id) REFERENCES customers(id),
    INDEX orders_customer (customer_id)
) ENGINE=InnoDB;

DROP PROCEDURE IF EXISTS customer_revenue;
DELIMITER //
CREATE PROCEDURE customer_revenue()
BEGIN
    SELECT c.name, COUNT(o.id) AS orders, COALESCE(SUM(o.total), 0) AS revenue
    FROM customers c LEFT JOIN orders o ON o.customer_id = c.id
    GROUP BY c.id;
END //
DELIMITER ;
"##,
            ),
            (
                "seed.sql",
                "USE {{snake}};\n\nINSERT INTO customers (name, email) VALUES\n    ('Ada', 'ada@example.com'),\n    ('Linus', 'linus@example.com');\n\nINSERT INTO orders (customer_id, total) VALUES (1, 12.50), (1, 9.90), (2, 42.00);\n\nCALL customer_revenue();\n",
            ),
            ("build.sql", "SOURCE schema.sql;\nSOURCE seed.sql;\n"),
        ],
        tests: &[],
        run: Some("mysql --user=root --password --execute=\"SOURCE build.sql\""),
        test_run: None,
        gitignore: "",
        main: "schema.sql",
    },
    Starter {
        title: "dbt Project",
        subtitle: "SQL · dbt + DuckDB · models & tests",
        language: "SQL",
        build: "dbt",
        default_name: "dbt_project",
        files: &[
            (
                "dbt_project.yml",
                "name: {{snake}}\nversion: \"0.1.0\"\nconfig-version: 2\nprofile: {{snake}}\n\nmodel-paths: [\"models\"]\nseed-paths: [\"seeds\"]\n\nmodels:\n  {{snake}}:\n    +materialized: view\n",
            ),
            (
                "profiles.yml",
                "{{snake}}:\n  target: dev\n  outputs:\n    dev:\n      type: duckdb\n      path: {{snake}}.duckdb\n",
            ),
            (
                "seeds/orders.csv",
                "id,customer,total\n1,Ada,12.50\n2,Ada,9.90\n3,Linus,42.00\n",
            ),
            (
                "models/customer_revenue.sql",
                "-- Revenue per customer, from the orders seed.\nselect\n    customer,\n    count(*) as orders,\n    sum(total) as revenue\nfrom {{ ref('orders') }}\ngroup by customer\n",
            ),
            (
                "models/schema.yml",
                "version: 2\n\nmodels:\n  - name: customer_revenue\n    columns:\n      - name: customer\n        tests: [unique, not_null]\n",
            ),
            (
                "pyproject.toml",
                "[project]\nname = \"{{kebab}}\"\nversion = \"0.1.0\"\nrequires-python = \">=3.10\"\ndependencies = [\"dbt-duckdb>=1.8\"]\n",
            ),
        ],
        tests: &[],
        run: Some("uv run dbt build --profiles-dir ."),
        test_run: None,
        gitignore: "target/\ndbt_packages/\nlogs/\n*.duckdb\n.venv/\n",
        main: "models/customer_revenue.sql",
    },
    Starter {
        title: "JSON Schema",
        subtitle: "JSON · schema + valid example",
        language: "JSON",
        build: "None",
        default_name: "json-schema",
        files: &[
            (
                "schema.json",
                r##"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://example.com/{{kebab}}.schema.json",
  "title": "{{name}}",
  "type": "object",
  "required": ["id", "name", "tags"],
  "properties": {
    "id": { "type": "integer", "minimum": 1 },
    "name": { "type": "string", "minLength": 1 },
    "email": { "type": "string", "format": "email" },
    "tags": { "type": "array", "items": { "type": "string" }, "uniqueItems": true }
  },
  "additionalProperties": false
}
"##,
            ),
            (
                "example.json",
                "{\n  \"id\": 1,\n  \"name\": \"Ada\",\n  \"email\": \"ada@example.com\",\n  \"tags\": [\"admin\", \"author\"]\n}\n",
            ),
        ],
        tests: &[],
        run: Some(
            "npx --yes -p ajv-cli@5 -p ajv-formats@3 ajv validate --spec=draft2020 -c ajv-formats -s schema.json -d example.json",
        ),
        test_run: None,
        gitignore: "",
        main: "schema.json",
    },
];
