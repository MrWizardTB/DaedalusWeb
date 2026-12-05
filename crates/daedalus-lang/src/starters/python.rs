//! Python starters (the Python edition): Django, CLIs, notebooks, data
//! apps, desktop and games. uv ones keep their dependencies in pyproject.

use super::Starter;

const GITIGNORE: &str = ".venv/\n__pycache__/\n*.pyc\n.pytest_cache/\n";

pub static STARTERS: &[Starter] = &[
    Starter {
        title: "Django Project",
        subtitle: "Python · Django 5 · uv",
        language: "Python",
        build: "uv",
        default_name: "django-site",
        files: &[
            (
                "pyproject.toml",
                "[project]\nname = \"{{kebab}}\"\nversion = \"0.1.0\"\nrequires-python = \">=3.10\"\ndependencies = [\"django>=5.0\"]\n",
            ),
            (
                "manage.py",
                r##"#!/usr/bin/env python
import os
import sys

if __name__ == "__main__":
    os.environ.setdefault("DJANGO_SETTINGS_MODULE", "{{snake}}.settings")
    from django.core.management import execute_from_command_line

    execute_from_command_line(sys.argv)
"##,
            ),
            ("{{snake}}/__init__.py", ""),
            (
                "{{snake}}/settings.py",
                r##"from pathlib import Path

BASE_DIR = Path(__file__).resolve().parent.parent

# Development only: set a real secret and DEBUG = False before deploying.
SECRET_KEY = "dev-only-change-me"
DEBUG = True
ALLOWED_HOSTS = ["localhost", "127.0.0.1"]

INSTALLED_APPS = [
    "django.contrib.admin",
    "django.contrib.auth",
    "django.contrib.contenttypes",
    "django.contrib.sessions",
    "django.contrib.messages",
    "django.contrib.staticfiles",
]

MIDDLEWARE = [
    "django.middleware.security.SecurityMiddleware",
    "django.contrib.sessions.middleware.SessionMiddleware",
    "django.middleware.common.CommonMiddleware",
    "django.middleware.csrf.CsrfViewMiddleware",
    "django.contrib.auth.middleware.AuthenticationMiddleware",
    "django.contrib.messages.middleware.MessageMiddleware",
    "django.middleware.clickjacking.XFrameOptionsMiddleware",
]

ROOT_URLCONF = "{{snake}}.urls"

TEMPLATES = [
    {
        "BACKEND": "django.template.backends.django.DjangoTemplates",
        "DIRS": [BASE_DIR / "templates"],
        "APP_DIRS": True,
        "OPTIONS": {
            "context_processors": [
                "django.template.context_processors.request",
                "django.contrib.auth.context_processors.auth",
                "django.contrib.messages.context_processors.messages",
            ],
        },
    },
]

WSGI_APPLICATION = "{{snake}}.wsgi.application"

DATABASES = {
    "default": {
        "ENGINE": "django.db.backends.sqlite3",
        "NAME": BASE_DIR / "db.sqlite3",
    }
}

LANGUAGE_CODE = "en-us"
TIME_ZONE = "UTC"
USE_I18N = True
USE_TZ = True

STATIC_URL = "static/"
DEFAULT_AUTO_FIELD = "django.db.models.BigAutoField"
"##,
            ),
            (
                "{{snake}}/urls.py",
                r##"from django.contrib import admin
from django.shortcuts import render
from django.urls import path


def home(request):
    return render(request, "home.html", {"name": "{{name}}"})


urlpatterns = [
    path("", home, name="home"),
    path("admin/", admin.site.urls),
]
"##,
            ),
            (
                "{{snake}}/wsgi.py",
                "import os\n\nfrom django.core.wsgi import get_wsgi_application\n\nos.environ.setdefault(\"DJANGO_SETTINGS_MODULE\", \"{{snake}}.settings\")\napplication = get_wsgi_application()\n",
            ),
            (
                "{{snake}}/asgi.py",
                "import os\n\nfrom django.core.asgi import get_asgi_application\n\nos.environ.setdefault(\"DJANGO_SETTINGS_MODULE\", \"{{snake}}.settings\")\napplication = get_asgi_application()\n",
            ),
            (
                "templates/home.html",
                "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title>{{ name }}</title></head>\n<body>\n  <h1>Hello from {{ name }}!</h1>\n  <p>Edit <code>templates/home.html</code>. Admin: <a href=\"/admin/\">/admin/</a></p>\n</body>\n</html>\n",
            ),
        ],
        tests: &[(
            "{{snake}}/tests.py",
            "from django.test import SimpleTestCase\n\n\nclass HomeTests(SimpleTestCase):\n    def test_home_greets(self):\n        response = self.client.get(\"/\")\n        self.assertContains(response, \"Hello from\")\n",
        )],
        run: Some("uv run python manage.py runserver"),
        test_run: Some("uv run python manage.py test {{snake}}"),
        gitignore: ".venv/\n__pycache__/\n*.pyc\ndb.sqlite3\n",
        main: "{{snake}}/urls.py",
    },
    Starter {
        title: "Typer CLI",
        subtitle: "Python · Typer · uv",
        language: "Python",
        build: "uv",
        default_name: "python-cli",
        files: &[
            (
                "pyproject.toml",
                "[project]\nname = \"{{kebab}}\"\nversion = \"0.1.0\"\nrequires-python = \">=3.10\"\ndependencies = [\"typer>=0.12\"]\n\n[dependency-groups]\ndev = [\"pytest>=8\"]\n",
            ),
            (
                "main.py",
                r##"import typer

app = typer.Typer(help="{{name}}: a command-line tool.")


def greeting(name: str) -> str:
    return f"Hello, {name}!"


@app.command()
def hello(name: str = typer.Argument("World"), shout: bool = False) -> None:
    """Greet NAME."""
    text = greeting(name)
    typer.echo(text.upper() if shout else text)


@app.command()
def version() -> None:
    """Show the version."""
    typer.echo("{{kebab}} 0.1.0")


if __name__ == "__main__":
    app()
"##,
            ),
        ],
        tests: &[(
            "test_main.py",
            "from typer.testing import CliRunner\n\nfrom main import app, greeting\n\n\ndef test_greeting():\n    assert greeting(\"Ada\") == \"Hello, Ada!\"\n\n\ndef test_hello_command():\n    result = CliRunner().invoke(app, [\"hello\", \"Ada\"])\n    assert result.exit_code == 0\n    assert \"Hello, Ada!\" in result.output\n",
        )],
        run: Some("uv run python main.py hello {{kebab}}"),
        test_run: Some("uv run pytest"),
        gitignore: GITIGNORE,
        main: "main.py",
    },
    Starter {
        title: "Jupyter Notebook",
        subtitle: "Python · JupyterLab · pandas · matplotlib",
        language: "Python",
        build: "uv",
        default_name: "notebook",
        files: &[
            (
                "pyproject.toml",
                "[project]\nname = \"{{kebab}}\"\nversion = \"0.1.0\"\nrequires-python = \">=3.10\"\ndependencies = [\"jupyterlab>=4\", \"pandas>=2\", \"matplotlib>=3.8\"]\n",
            ),
            (
                "analysis.ipynb",
                r##"{
 "cells": [
  {
   "cell_type": "markdown",
   "metadata": {},
   "source": ["# {{name}}\n", "\n", "A starter notebook: load data, look at it, plot it."]
  },
  {
   "cell_type": "code",
   "execution_count": null,
   "metadata": {},
   "outputs": [],
   "source": ["import pandas as pd\n", "\n", "df = pd.read_csv(\"data.csv\")\n", "df.describe()"]
  },
  {
   "cell_type": "code",
   "execution_count": null,
   "metadata": {},
   "outputs": [],
   "source": ["ax = df.plot(x=\"month\", y=\"sales\", kind=\"bar\", legend=False)\n", "ax.set_ylabel(\"sales\");"]
  }
 ],
 "metadata": {
  "kernelspec": {"display_name": "Python 3", "language": "python", "name": "python3"},
  "language_info": {"name": "python"}
 },
 "nbformat": 4,
 "nbformat_minor": 5
}
"##,
            ),
            (
                "data.csv",
                "month,sales\nJan,120\nFeb,135\nMar,160\nApr,148\nMay,190\nJun,210\n",
            ),
        ],
        tests: &[],
        run: Some("uv run jupyter lab"),
        test_run: None,
        gitignore: ".venv/\n__pycache__/\n.ipynb_checkpoints/\n",
        main: "analysis.ipynb",
    },
    Starter {
        title: "Streamlit App",
        subtitle: "Python · Streamlit · data app",
        language: "Python",
        build: "uv",
        default_name: "streamlit-app",
        files: &[
            (
                "pyproject.toml",
                "[project]\nname = \"{{kebab}}\"\nversion = \"0.1.0\"\nrequires-python = \">=3.10\"\ndependencies = [\"streamlit>=1.38\", \"pandas>=2\"]\n",
            ),
            (
                "app.py",
                r##"import pandas as pd
import streamlit as st

st.title("{{name}}")
name = st.text_input("Your name", "World")
st.write(f"Hello, {name}!")

n = st.slider("Points", 5, 100, 20)
df = pd.DataFrame({"x": range(n), "y": [i * i for i in range(n)]})
st.line_chart(df, x="x", y="y")
"##,
            ),
        ],
        tests: &[],
        run: Some("uv run streamlit run app.py"),
        test_run: None,
        gitignore: GITIGNORE,
        main: "app.py",
    },
    Starter {
        title: "Tkinter Desktop App",
        subtitle: "Python · Tkinter · standard library only",
        language: "Python",
        build: "None",
        default_name: "tk-app",
        files: &[(
            "main.py",
            r##"import tkinter as tk
from tkinter import ttk


class App(tk.Tk):
    def __init__(self) -> None:
        super().__init__()
        self.title("{{name}}")
        self.geometry("360x180")
        self.clicks = 0
        frame = ttk.Frame(self, padding=16)
        frame.pack(fill="both", expand=True)
        ttk.Label(frame, text="Hello from {{name}}!", font=("", 16)).pack(pady=8)
        self.status = ttk.Label(frame, text="Not clicked yet")
        ttk.Button(frame, text="Click me", command=self.on_click).pack()
        self.status.pack(pady=8)

    def on_click(self) -> None:
        self.clicks += 1
        self.status.config(text=f"Clicked {self.clicks} times")


if __name__ == "__main__":
    App().mainloop()
"##,
        )],
        tests: &[],
        run: Some("python3 main.py"),
        test_run: None,
        gitignore: "__pycache__/\n",
        main: "main.py",
    },
    Starter {
        title: "Pygame Game",
        subtitle: "Python · pygame-ce · uv",
        language: "Python",
        build: "uv",
        default_name: "pygame-game",
        files: &[
            (
                "pyproject.toml",
                "[project]\nname = \"{{kebab}}\"\nversion = \"0.1.0\"\nrequires-python = \">=3.10\"\ndependencies = [\"pygame-ce>=2.5\"]\n",
            ),
            (
                "main.py",
                r##"import pygame

WIDTH, HEIGHT, SPEED = 640, 480, 300


def main() -> None:
    pygame.init()
    screen = pygame.display.set_mode((WIDTH, HEIGHT))
    pygame.display.set_caption("{{name}}")
    clock = pygame.time.Clock()
    player = pygame.Rect(WIDTH // 2 - 24, HEIGHT // 2 - 24, 48, 48)
    running = True
    while running:
        dt = clock.tick(60) / 1000
        for event in pygame.event.get():
            if event.type == pygame.QUIT:
                running = False
        keys = pygame.key.get_pressed()
        player.x += (keys[pygame.K_RIGHT] - keys[pygame.K_LEFT]) * SPEED * dt
        player.y += (keys[pygame.K_DOWN] - keys[pygame.K_UP]) * SPEED * dt
        player.clamp_ip(screen.get_rect())
        screen.fill((30, 31, 34))
        pygame.draw.rect(screen, (91, 123, 255), player, border_radius=8)
        pygame.display.flip()
    pygame.quit()


if __name__ == "__main__":
    main()
"##,
            ),
        ],
        tests: &[],
        run: Some("uv run python main.py"),
        test_run: None,
        gitignore: GITIGNORE,
        main: "main.py",
    },
];
