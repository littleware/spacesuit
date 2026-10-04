# Visual asset provenance

Every asset in this directory is original work made for Spacesuit and follows
the [Spacesuit visual brief](visual-brief.md). No pre-existing product asset,
template, stock illustration, generated image, traced geometry, or third-party
artwork is included.

Public developer-tool READMEs were reviewed as editorial quality benchmarks:
art should explain the product, one visual grammar should span the complete
asset family, and the opening should move from proposition to proof quickly.
No benchmark image was used as an SVG input, traced, remixed, transformed, or
copied for composition, geometry, palette, type, or iconography.

## Logo

The logo in `logo/` was constructed from scratch as exact vector geometry in
code: straight lines and true circular arcs, exact parallel offsets for strokes,
and exact boolean unions, written out as cubic Bezier curves. The wordmark was
outlined from Big Shoulders Bold (SIL Open Font License 1.1). No image
generator was used at any stage, including ideation.

The construction code was written by Claude Opus 5.5, an AI model, in a chat
session directed by the owner, who selected the design in an identity review.
The files were delivered with an embedded content-credentials block naming that
session. The block was removed from every SVG and PNG so that the masters equal
the bytes recorded below; removing it changed no path data and no pixel. The
document titles inside the PDF and EPS exports use a plain hyphen.

| Asset | Purpose | Method | Fonts | License | Accessibility |
| --- | --- | --- | --- | --- | --- |
| `logo/svg/` | Canonical masters: symbol, small-size symbol, wordmark, horizontal and stacked lockups, each in five colorways | Constructed geometry; outlined wordmark | Big Shoulders Bold as outlines; no font dependency | Apache-2.0 with the repository | Title `Spacesuit`; the shape carries the meaning in one color |
| `logo/pdf/`, `logo/print/` | Vector PDF (RGB), CMYK PDF and EPS (FOGRA39), Pantone spot-color PDF | Written from the same geometry; CMYK by ICC conversion | None | Apache-2.0 with the repository | Same artwork as the masters |
| `logo/png/` | Transparent exports, 16 to 2048 px | Rendered from the SVG masters | None | Apache-2.0 with the repository | Same artwork as the masters |
| `logo/app-icon/`, `logo/favicon/` | macOS, Windows, and Slack app icons; website favicons | Rendered from the same geometry; 16 to 32 px sizes use the small-size symbol | None | Apache-2.0 with the repository | Reviewed at actual pixel sizes; contrast of every key part at least 3:1 |
| `logo/social/` | Repository social preview, Open Graph card, avatar | Rendered; the cards' headline text is set in Big Shoulders Bold and Inter | Rendered text only | Apache-2.0 with the repository | Mark kept inside the avatar's circular safe area |
| `logo/terminal/` | Command-line banner | Block-character text art generated in code from a rendering of the small-size symbol | None | Apache-2.0 with the repository | Plain-text and ANSI versions |
| `logo/guidelines/spacesuit-logo-guidelines.pdf` | Illustrated usage guidelines | Rendered document | Embedded subsets of open-licensed fonts | Apache-2.0 with the repository | Text document |

The SVG masters are the editable source of record. The construction code that
generated them, and the editable sources of the social cards and the
guidelines, are kept with the delivered logo package outside this repository.
The construction code reproduces the SVG masters byte for byte.

## Diagrams

| Asset | Purpose | Method | Fonts | License | Accessibility |
| --- | --- | --- | --- | --- | --- |
| `spacesuit-hero-vertical.svg` | Narrow Mission Control documentation overview | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful documentation alt text |
| `spacesuit-hero.svg` | Wide Mission Control documentation overview | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description |
| `spacesuit-architecture-vertical.svg` | Narrow architecture documentation explanation | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful documentation alt text |
| `spacesuit-architecture.svg` | Wide architecture documentation explanation | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description |
| `spacesuit-radio-vertical.svg` | Narrow Radio documentation topology | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful documentation alt text |
| `spacesuit-radio.svg` | Wide Radio documentation topology | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description |

Authoring environment: original plain-text SVG geometry edited inside the
Spacesuit repository. On 2026-10-03 Claude Opus 5.5, an AI model, redrew the
six diagrams in the visual brief's diagram treatment in an owner-directed
session. The layout and wording were kept, apart from a few labels moved clear of
lines and card edges; the colors, line styles, arrowheads, and gate markers
changed. The gate marker is the gleam path of the logo symbol. Raster previews
of each diagram at its native width were produced only for visual review. No
image generator, traced artwork, embedded raster payload, or external design
asset was used.

## Canonical sources

| Canonical source | SHA-256 |
| --- | --- |
| `spacesuit-architecture.svg` | `742ed2dba78ee224830f415ed2df2b4111d7722cdfb631dbd2a9ce68fe56f0f2` |
| `spacesuit-architecture-vertical.svg` | `9a291671cce0a577bc954437ec1c30bf423c6aa39a51e3f2eabefefa10be535c` |
| `spacesuit-hero.svg` | `5c6de5835d839f55e48ef47ba09749422466bc94f57f97797e542e072c21fecf` |
| `spacesuit-hero-vertical.svg` | `39375d90404889ba34a9a1c9251015a4c293bd0debd437b7653cdc4dca6e4aa8` |
| `spacesuit-radio.svg` | `a93698678c673dbc052a05e4ffd611b3f6ebe4617b537bdcdc5c877348ada065` |
| `spacesuit-radio-vertical.svg` | `35393a9f58e77f38ae2404add090611cbc3eaf36ec819f72f75ac0c50a35799b` |
| `logo/svg/spacesuit-lockup-horizontal-color-reversed.svg` | `54f9778ae4d8d0035db3003e289e02104da37f0f7ac4d99c66964774328e6843` |
| `logo/svg/spacesuit-lockup-horizontal-color.svg` | `3af57c2a0ff9d3b6223aeb34c91cc5228ddd51122560f33178a0cf5cf81ea78e` |
| `logo/svg/spacesuit-lockup-horizontal-grayscale.svg` | `873037756d1eb4936e7b3fc715620c01cc2186122b12422e42cb6d20262aa5ee` |
| `logo/svg/spacesuit-lockup-horizontal-mono-dark.svg` | `27c3968e7b036a844a688bf0da0d744e95b5d3b688edaaa97ba72a8ccb154e00` |
| `logo/svg/spacesuit-lockup-horizontal-mono-light.svg` | `d7a203522c0b4e1186c8ade9cbce4a98cfcce3c2722df46401e5552566139717` |
| `logo/svg/spacesuit-lockup-stacked-color-reversed.svg` | `63c034223df2ab6a432e27dd30f48bac5172912f32255691726f86a3e2a9fa96` |
| `logo/svg/spacesuit-lockup-stacked-color.svg` | `912be88788033d4c9d93c49e5a5652b103610843316f3cace05ddfc5312811ec` |
| `logo/svg/spacesuit-lockup-stacked-grayscale.svg` | `68e478fa38d8e2c0f6f56bdbaaa77baf450a85098ffd5b7065dfc09bf54ef526` |
| `logo/svg/spacesuit-lockup-stacked-mono-dark.svg` | `565b1a2f3ac2072d7cf983d40cccb85c1cf08a08139c76e47dbccdfed94e3a20` |
| `logo/svg/spacesuit-lockup-stacked-mono-light.svg` | `5f471f9c3ff35973467fc8cf6e5e6041578a9abc31108517aa13384e54d86d5c` |
| `logo/svg/spacesuit-symbol-color-reversed.svg` | `61a4e50fdadb11d4eee9b9c23b1ffd9899b69a678fc8c4ece84df30d8c12df48` |
| `logo/svg/spacesuit-symbol-color.svg` | `57b0b3b234f9109fcf8a62c83646a13cc135b24e27bd407f185d457b22d311b7` |
| `logo/svg/spacesuit-symbol-grayscale.svg` | `27045d029af58c71d447a7b21d8f112d3355a2e3bb879bd8fa1410e46753039d` |
| `logo/svg/spacesuit-symbol-mono-dark.svg` | `fe4f8c11dbb470416bfd2cb580682f61ec992071061e2179cc613763e10e1900` |
| `logo/svg/spacesuit-symbol-mono-light.svg` | `cb4437d65d2752dd60c247e01743ef0b8aaffd0efa864a18d4d2a0773db8692c` |
| `logo/svg/spacesuit-symbol-small-color-reversed.svg` | `72bedb39afdfcaa59f0659bfb345d51d3ed5263a9c0eb6cf9de4223edef65f40` |
| `logo/svg/spacesuit-symbol-small-color.svg` | `12b6f06259d405d7ca4901710b2a816c09cbc4bf7b0def29a4036629a61cce4d` |
| `logo/svg/spacesuit-symbol-small-grayscale.svg` | `16bd52e5d5a8bd943ae1133204c71cb54d8b538b6e8eb7bcca0be21d7138e973` |
| `logo/svg/spacesuit-symbol-small-mono-dark.svg` | `a2ea9b6b914e6e4551d66b85f1d55306082318d1be839091c7e92e1c1c544371` |
| `logo/svg/spacesuit-symbol-small-mono-light.svg` | `4ee9be69636cb68678ee335bc8f181a8b2dd6d0d0825ab8d696eb175f07f2006` |
| `logo/svg/spacesuit-wordmark-color-reversed.svg` | `10bcfe58132ef444de3991f19b7189914d6d0682c9486217a3b745dd0be06ef6` |
| `logo/svg/spacesuit-wordmark-color.svg` | `7a7ff08adcd1b30da4e549240874c18a1ba8a3c8a4b9a9f63fe5f93842562f8e` |
| `logo/svg/spacesuit-wordmark-grayscale.svg` | `cae9192ec6768cad4e15a7b8a079d28393ced374fd150c86e7fa2534b761ed17` |
| `logo/svg/spacesuit-wordmark-mono-dark.svg` | `7a7ff08adcd1b30da4e549240874c18a1ba8a3c8a4b9a9f63fe5f93842562f8e` |
| `logo/svg/spacesuit-wordmark-mono-light.svg` | `2266fa74a4a7a5a04f70b38d4fbf27cba6425e322d5282f8f5105ae50c4dfe22` |

The diagram hashes are calculated from the LF-normalized bytes stored by Git. A
Windows checkout that converts those files to CRLF will have different raw
working-tree hashes without changing the committed sources. The logo masters
contain no line breaks and are stored byte for byte, so their hashes are the
same in every checkout. The digest of every other logo file is recorded in the
public content manifest.

## Verification properties

- Titles, descriptions, and Markdown alt text are meaningful. Every SVG master
  has the title `Spacesuit`.
- SVGs contain no external resource, script, raster payload, or font link. The
  SVG masters contain only flat-filled paths. The one style block is in
  `logo/favicon/favicon-adaptive.svg`, where it switches the mark's colors with
  the browser theme.
- SVGs use flat fields and strokes with no gradient, filter, glow, shadow, or
  animation dependency.
- Shape, label, and line style preserve meaning without relying on color. The
  symbol reads as the same shape in one color.
- Canonical sources remain editable and render without clipping. Responsive
  wide and narrow compositions preserve the hierarchy and essential labels in
  their focused documentation contexts.
- The symbol is reviewed at 16, 24, 32, and 48 px; the small-size symbol is used
  from 16 to 24 px.
- The contrast of every key part against `#FFFFFF` and `#0D1117`, and
  color-vision simulations (protanopia, deuteranopia, tritanopia,
  achromatopsia), are in the logo guidelines.
