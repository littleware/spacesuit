# Spacesuit logo

**Clipped in.** The one piece of gear that lets you work somewhere hard — and its gate only opens on your say.

The logo is a carabiner, the tether, whose gate is drawn as a gleam of light, so on dark backgrounds the same loop also reads as a helmet. This folder holds the logo files and the rules for using them. The illustrated guidelines are in [`guidelines/spacesuit-logo-guidelines.pdf`](guidelines/spacesuit-logo-guidelines.pdf); how the files were made is in [`PROVENANCE.md`](PROVENANCE.md).

Version 1.0 · October 2026

## Quick start

README header, from the repository root (GitHub shows the right file for the reader's theme):

```html
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/brand/svg/spacesuit-lockup-horizontal-color-reversed.svg">
  <img alt="Spacesuit" width="360" src="docs/brand/svg/spacesuit-lockup-horizontal-color.svg">
</picture>
```

Website favicons (copy the files in `favicon/` to the site root):

```html
<link rel="icon" href="/favicon.ico" sizes="32x32">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="/apple-touch-icon.png">
```

`favicon.svg` is the mark on its Graphite tag, which reads on light and dark tabs alike. For the bare mark that follows the browser's theme instead, link `favicon-adaptive.svg`.

Social: upload `social/spacesuit-github-social-preview-1280x640.png` under the repository's Settings → Social preview, and point `og:image` at `social/spacesuit-open-graph-1200x630.png`.

## Which file for which job

| Job | Use |
| --- | --- |
| Website, docs, README | `svg/spacesuit-lockup-horizontal-color.svg` on light, `…-color-reversed.svg` on dark |
| Slides, office documents, video | `png/` at 2× the display size (1024 or 2048) |
| Offset print | `print/…-cmyk.pdf` or `…-cmyk.eps` |
| Screen printing, T-shirts, stickers | `print/…-color-spot.pdf` (Pantone separations) |
| Embroidery, engraving | `svg/spacesuit-symbol-mono-dark.svg`, given to the embroidery digitiser |
| macOS app and disk image | `app-icon/macos/` (`.icns`, `.iconset`, 1024 master) |
| Windows installer and taskbar | `app-icon/windows/spacesuit-app-icon-windows.ico` |
| Radio Slack app | `app-icon/slack/` (512 or 1024 px) |
| Browser tab | `favicon/` |
| Profile avatars | `social/spacesuit-avatar-400x400.png` (safe inside a circular crop) |
| Repository social preview, Open Graph | `social/` |
| Command-line banner | `terminal/` |

## Folders

| Folder | Contents |
| --- | --- |
| `guidelines/` | The logo guidelines (PDF, 15 pages): idea, construction, family, clear space, colour, contrast, type, small sizes, icons, do and don't, diagrams, files. |
| `svg/` | Masters and the editable source of record. Clean SVG paths, no raster images, no external references, text outlined. RGB. |
| `pdf/` | Vector PDF of every SVG (RGB). |
| `print/` | CMYK PDF and EPS (FOGRA39) of every SVG, plus spot-colour PDFs (`…-color-spot.pdf`) with Pantone separations. |
| `png/` | Transparent PNGs. Symbols at 16, 32, 48, 64, 128, 256, 512, 1024 and 2048 px; lockups and wordmarks at 64–2048 px wide. |
| `app-icon/` | macOS (1024 px master on the macOS grid, `.icns`, `.iconset`, SVG, PDF), Windows (`.ico` with 16, 24, 32, 48 and 256 px, plus PNGs), Slack (512 and 1024 px, SVG). |
| `favicon/` | `favicon.svg`, `favicon-adaptive.svg` (follows the browser's light or dark theme), `favicon.ico` (16, 32, 48), PNGs, `apple-touch-icon.png`, 192 and 512 px icons. Standard web names so they drop straight into a site. |
| `social/` | Repository social preview 1280 × 640, Open Graph 1200 × 630, avatar 400 × 400 (PNG and SVG) with a circular-crop safe area. |
| `terminal/` | `banner.txt` (plain text) and `banner.ansi` (with colour codes) for CLI banners. |

## Layouts

| Layout | Use |
| --- | --- |
| `symbol` | Carabiner with the gleam gate. `color` and `grayscale` put it on the Graphite visor tag; other colourways are the bare mark. |
| `symbol-small` | Small cut for 16–24 px (heavier body, blunter gleam, wider gaps). |
| `wordmark` | SPACESUIT in Big Shoulders Bold capitals, outlined. |
| `lockup-horizontal` | Primary logo (README, site header). |
| `lockup-stacked` | Square and tall spaces. |

Colourways: `color` (light backgrounds), `color-reversed` (dark backgrounds), `mono-dark` (one colour on light), `mono-light` (one colour, reversed, on dark), `grayscale`.

File names: `spacesuit-<layout>-<colourway>[-<size>].<ext>`. Favicons keep their standard web names (`favicon.ico`, `apple-touch-icon.png`, …) so they can be dropped into a site unchanged.

## The idea

- **Equipped.** A carabiner is the most basic, most trusted piece of equipment for working where you otherwise could not — climbers, riggers and spacewalkers are all clipped in. Equip your agents.
- **Control.** The gate is the deliberate opening: one strong closed loop with exactly one way through, which opens only when you open it. Set the rules.
- **Contact.** A carabiner exists to keep you attached. Spacewalkers stay tethered to the station; your agent stays clipped to you over Radio.
- **Continuity.** The tether moves with you — wherever you pick up, you are still connected to the same work.

Practical, workmanlike and optimistic, with no AI magic: a real tool developers already trust with their weight. It reads in one glance, and the gleam brings in the suit without drawing it. Nothing in the developer-tool category looks like it.

## Colour — “High-vis”

| Colour | HEX | RGB | CMYK (FOGRA39) | Nearest Pantone | On #FFFFFF | On #0D1117 | Use |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Tether Yellow | `#FFC72C` | 255 199 44 | 4 24 88 0 | 123 C (ΔE 0.0) | 1.56:1 | 12.13:1 | The shell. Mark colour on dark grounds and on the visor tag; the field for social cards, stickers and slides. |
| Graphite | `#1F2022` | 31 32 34 | 80 70 58 81 | Neutral Black C (ΔE 1.1) | 16.30:1 | 1.16:1 | The visor: the tag and the app icon. Mark and wordmark on light grounds. |
| Glint White | `#FFFFFF` | 255 255 255 | 0 0 0 0 | none: unprinted paper, or opaque white ink on dark stock | 1.00:1 | 18.92:1 | The gleam, and only the gleam: on dark grounds and on the visor tag. |
| Chalk | `#F4F1EA` | 244 241 234 | 5 5 9 0 | 9224 C (ΔE 3.8) | 1.13:1 | 16.78:1 | Wordmark on dark grounds; light surfaces. |

Proportion: Tether Yellow 40%, Graphite 40%, Chalk 15%, Glint White 5%. Yellow is the shell and the field for big moments (social cards, stickers, slides). Graphite is the visor: the tag, the app icon and text on light. Glint White is only ever the gleam. Chalk is text on dark. Never yellow text or yellow line art on white.

CMYK values are ICC conversions from sRGB to FOGRA39 (ISO Coated v2), relative colorimetric with black-point compensation. Pantone references are the nearest Solid Coated match by CIEDE2000 against published sRGB equivalents. Confirm both against a physical Pantone guide and a press proof before printing.

Contrast is WCAG 2 relative-luminance contrast. Graphics need at least 3:1. Colour-vision checks (protanopia, deuteranopia, tritanopia, achromatopsia) are in the guidelines.

## Typography

- **Wordmark:** Big Shoulders Bold (Patric King / The Big Shoulders Project Authors), SIL Open Font License 1.1. Set in capitals, tracked +46/1000 em, outlined.
- **Supporting type:** Inter Regular / Medium / SemiBold (SIL OFL 1.1) for text and UI; Big Shoulders Bold for short display lines in capitals.

The logo files contain outlines only, so no font is needed to use them.

## Clear space and minimum sizes

X = the height of the letter S in the wordmark (in a lockup) or ¼ of the symbol height (symbol alone). Keep X clear on all sides.

| Element | Minimum on screen | Minimum in print |
| --- | --- | --- |
| Symbol | 16 px (small cut ≤ 24 px) | 5 mm |
| Horizontal lockup | 120 px wide | 28 mm wide |
| Stacked lockup | 64 px wide | 16 mm wide |
| Wordmark | 72 px wide | 18 mm wide |

## Small sizes

Use the small cut from 16 to 24 px and the master from 32 px up. In browser tabs and on Windows the mark sits on the Graphite visor tag.

- Body 4u → 5.2u, and the gleam's tips grow from r 1.45u and 0.5u to r 1.5u and 0.9u, so the tail never drops below one pixel at 16 px.
- Gaps at the ends of the gate 1.25u → 2.1u, so the opening survives anti-aliasing.
- Loop slightly wider (17u × 12u) to keep the inside open.
- Favicons and the 16–32 px Windows and macOS icon slots are built from the small cut.

## Rules

- Use the Graphite visor tag on light backgrounds and the bare mark (yellow shell, white gleam) on dark backgrounds.
- Never set the yellow mark, yellow text or yellow line art on white (1.56:1).
- Keep the −30° angle; align by the bounding box.
- Never close the gate, join it to the body, or add details inside the loop: no visor outline, prompt, second highlight or radio waves.
- The gleam is always a flat shape — white on dark, the body's colour in one-colour work. No stretching, recolouring outside the palette, outlines, gradients, glows or shadows.

## Diagrams

Panels become Chalk with Graphite outlines; connection lines stay Graphite; gate markers become the brand gate (a small yellow gleam outlined in Graphite, set into a break in the line like the carabiner's gate); denied transitions use Stop red. Oxygen cyan and Signal lime retire.

## Motion

Video intro: the gate swings open, the carabiner clips onto the wordmark, and the gate snaps shut and catches the light.

## Trademark and licence

- **A formal trademark clearance search is still required before registration**, in every market where Spacesuit will be used.
- The logo uses no elements, colours or lettering associated with other brands or with any space agency, and implies no affiliation or endorsement.
- Like the other visual assets in this repository, these files are licensed with the repository under Apache-2.0 (see [`PROVENANCE.md`](PROVENANCE.md)). Apache-2.0 grants no permission to use the Spacesuit name or logo as trademarks beyond describing the origin of the work (section 6).
- Big Shoulders and Inter are licensed under the SIL Open Font License 1.1. The logo files are outlined artwork and contain no font software.
