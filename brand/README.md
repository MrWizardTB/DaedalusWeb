# Daedalus Web: brand

The **Labyrinth Tile**, the Daedalus mark: a rounded tile holding a maze with
one clear path to the centre. Daedalus built the labyrinth; the IDEs are the
one way through it to your code. The master kit (lockups, one-colour marks,
wordmark, favicons, rules) is in the Daedalus brand kit
(`DaedalusIDEs/media/brand/kit`, `BRAND.md`), also downloadable from the
website. These files were made from it by `scripts/make-brand.py` in
DaedalusIDEA; don't edit them by hand.

![banner](banner.svg)

| File | Use |
|---|---|
| `icon.svg`, `icon-<n>.png`, `icon.png` (1024), `icon.ico` | app icon (the 16 to 32 px files use the small cut) |
| `icon-small.svg` | the small cut as SVG (32 px and smaller) |
| `mark.svg` | the tile on its own, in this app's colour |
| `mark-mono.svg` | one colour, the path cut out (print, engraving) |
| `logo.svg` / `logo.png` | mark + name, for dark backgrounds |
| `logo-light.svg` / `logo-light.png` | mark + name, for light backgrounds |
| `banner.svg` | README banner, 1280×320 (made by `media/brand/banners.py`) |
| `source.jpg` (where present) | the edition image behind the banner |

## Colour

| Role | Hex |
|---|---|
| Tile (this app's colour, `packaging/editions.tsv`) | `#5B7BFF` |
| Path and centre on this tile | `#F5F1E8` |
| Night / Stone / Gold (the master mark) | `#0b1120` / `#ece6d8` / `#e8b04b` |

## Rules (from BRAND.md)

- Clear space: a quarter of the tile's width on every side.
- Minimum size 24 px; below 32 px use the small cut (`icon-small.svg`).
- Don't rotate or mirror the maze, add or remove rings, recolour the centre
  (Gold, or the path colour on app tiles), or add shadows, outlines or gradients.
- The name is set in Bricolage Grotesque Bold, as outlines in the SVGs.
