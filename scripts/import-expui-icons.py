#!/usr/bin/env python3
"""Import the Daedalus ExpUI icon set (16×16, light + `_dark` variants).

- Single-colour icons replace the tinted `ui/` icons: their one colour becomes
  `currentColor`, so the existing tint (text colour, green Run, red errors…)
  and every theme keep working.
- Full-colour icons (code symbols, language badges the pack lacked) go to
  `expui/` as light/dark pairs; `icons.rs` picks one by the theme.

Usage: scripts/import-expui-icons.py <icons dir>   (e.g. ~/Downloads/daedalus-expui-icons/icons)
"""
import re
import sys
from pathlib import Path

UI = Path(__file__).resolve().parent.parent / "crates/daedalus-ui/assets/icons"

# ExpUI name -> existing ui/ file (tinted).
MONO = {
    "add": "add", "ai-assistant": "ai-assistant", "archive-file": "archive", "bookmark": "bookmark",
    "branch": "branch", "build": "build", "close": "close", "commit": "commit", "database": "database",
    "debug": "debug", "delete": "delete", "file": "file", "folder": "folder", "folder-open": "folder-open",
    "image-file": "image", "live-share": "live-share", "lock": "lock", "notifications": "notifications",
    "package": "package", "plugin": "plugin", "print": "print", "refresh": "refresh", "run": "run",
    "search": "search", "settings": "settings", "source-root": "source-root", "structure": "structure",
    "terminal": "terminal", "test-root": "test-folder",
}
# Full-colour, kept as light/dark pairs in expui/.
COLOUR = ["class", "method", "field", "enum", "interface", "variable",
          "lang-lua", "lang-yaml", "lang-xml", "lang-zig", "lang-julia", "lang-r"]

HEX = re.compile(r"#[0-9A-Fa-f]{6}")


def tintable(svg: str) -> str:
    colours = {c.upper() for c in HEX.findall(svg)} - {"#FFFFFF"}
    if len(colours) != 1 or "#FFFFFF" in svg.upper():
        raise ValueError(f"not single-colour: {sorted(colours)}")
    (only,) = colours
    return re.sub(only, "currentColor", svg, flags=re.IGNORECASE)


def main(src: Path) -> None:
    (UI / "expui").mkdir(exist_ok=True)
    for name, target in MONO.items():
        text = (src / f"{name}.svg").read_text()
        (UI / "ui" / f"{target}.svg").write_text(tintable(text))
    for name in COLOUR:
        for suffix in ("", "_dark"):
            f = src / f"{name}{suffix}.svg"
            (UI / "expui" / f.name).write_bytes(f.read_bytes())
    print(f"{len(MONO)} tinted icons replaced, {len(COLOUR)} colour pairs in expui/")


if __name__ == "__main__":
    main(Path(sys.argv[1]).expanduser())
