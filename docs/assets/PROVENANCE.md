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

The logo was created by the project owner, who selected the design in an
identity review and revised the gleam on 2026-10-03: its top is cut square and
as wide as the body, it swells to 4.8u a third of the way down, and it tapers
to a fine tail. The files were built from the construction code and copied into
the repository exactly as built, together with the guidelines. The document
titles inside the PDF and EPS exports use a plain hyphen.

| Asset | Purpose | Method | Fonts | License | Accessibility |
| --- | --- | --- | --- | --- | --- |
| `logo/svg/` | Canonical masters: symbol, small-size symbol, wordmark, horizontal and stacked lockups, each in five colorways | Constructed geometry; outlined wordmark | Big Shoulders Bold as outlines; no font dependency | Apache-2.0 with the repository | Title `Spacesuit`; the shape carries the meaning in one color |
| `logo/pdf/`, `logo/print/` | Vector PDF (RGB), CMYK PDF and EPS (FOGRA39), Pantone spot-color PDF | Written from the same geometry; CMYK by ICC conversion | None | Apache-2.0 with the repository | Same artwork as the masters |
| `logo/png/` | Transparent exports, 16 to 2048 px | Rendered from the SVG masters | None | Apache-2.0 with the repository | Same artwork as the masters |
| `logo/app-icon/`, `logo/favicon/` | macOS, Windows, and Slack app icons; website favicons | Rendered from the same geometry; 16 to 32 px sizes use the small-size symbol | None | Apache-2.0 with the repository | Reviewed at actual pixel sizes; contrast of every key part at least 3:1 |
| `logo/social/` | Repository social preview, Open Graph card, avatar | Rendered; the cards' headline text is set in Big Shoulders Bold and Inter | Rendered text only | Apache-2.0 with the repository | Mark kept inside the avatar's circular safe area |
| `logo/terminal/` | Command-line banner | Block-character text art generated in code from a rendering of the small-size symbol | None | Apache-2.0 with the repository | Plain-text and ANSI versions |
| `logo/guidelines/spacesuit-logo-guidelines.pdf` | Illustrated usage guidelines | Rendered document | Embedded subsets of open-licensed fonts | Apache-2.0 with the repository | Text document |
| `logo/mockups/` | The logo in use: README header on light and dark, browser tab, dock and taskbar, chat app icon, social card, stickers, title slide, T-shirt | Rendered from the same geometry; placeholder interface text set in Inter and JetBrains Mono, headlines in Big Shoulders Bold | Rendered text only | Apache-2.0 with the repository | Illustrations of use; meaningful alt text in the content manifest |

The SVG masters are the editable source of record. The construction code that
generated them, and the editable sources of the social cards, the guidelines,
and the mockups, are kept with the delivered logo package outside this
repository.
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
Spacesuit repository. On 2026-10-07, by owner decision, the six diagrams
returned to their original geometry, line styles, arrowheads, and port gates,
replacing the 2026-10-03 redraw. The redraw's label moves that cleared lines and
card edges were kept. The original colors were then nudged toward the logo: the
lime accent became Tether Yellow, the navy fields and slate lines lost some
saturation, the light field moved slightly toward Chalk, and Warning coral moved
slightly toward red. On light fields the yellow gates and lights gained a Deep
space outline and the yellow lines a Deep space casing. After comparing five
candidate themes, the owner chose Periwinkle as the default connection color,
replacing the original cyan. On light fields the connection lines, light card
outlines, and coral text use deeper shades for contrast, and the arrowhead
markers were renamed by role so that a theme change is a pure color swap. The
themes and rules are recorded in the visual brief. Later on 2026-10-07, also
by owner decision, the Mission Control and architecture diagrams gained Codex
Desktop and the Codex CLI as clients, with the Desktop SSH path, and a dashed
planned card for other models and agent harnesses. On 2026-10-08, by owner
correction, Codex Remote became OpenAI's relay: a paired phone and Codex Desktop
in remote mode connect to it, the environment dials out to it through the host
egress allowlist, only the Codex CLI keeps the host-loopback tunnel, and the
planned card takes the connection color. Later on 2026-10-08, by owner
decision, the planned card split by side: the client side groups clients by
harness, with planned Claude Code, Claude Desktop, and Pi clients and Slack
Radio as the only client for any harness, and the environment gains an agent
harness group with the Codex app-server today and planned Claude Agent SDK and
Pi harness cards. Later on 2026-10-08, also by owner decision, the two Radio
diagrams gained a Planned providers lane below the Slack path, with separate
planned cards for Discord, Matrix, Telegram, and Teams that each name the
provider's own connection and encryption facts; the other four diagrams keep
Slack as Radio's only provider. Raster previews of each
diagram at its native width were produced only for visual review. No image
generator, traced artwork, embedded raster payload, or external design asset
was used.

## Website diagrams

| Asset | Purpose | Method | Fonts | License | Accessibility |
| --- | --- | --- | --- | --- | --- |
| `spacesuit-on-your-computer-light.svg`, `spacesuit-on-your-computer-dark.svg` | Spacesuit on the owner's computer, on the website's home page and in its launch post | SVG geometry and text written by a drawing script, once for light and once for dark backgrounds | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful alt text |
| `spacesuit-private-cloud-light.svg`, `spacesuit-private-cloud-dark.svg` | Spacesuit on the owner's cluster, in the same two places | The same script | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful alt text |

These four SVG files are kept with the website's source in `site/media/diagrams/`,
outside this directory, and follow the same rules. Each SVG is its own editable
source. The drawing script is kept outside this repository.

At phone width, `site/.vitepress/theme/components/NarrowDiagram.vue` presents
both hosting arrangements as a vertical flow in light or dark mode. The
component contains the original HTML, text and CSS under Apache-2.0. It uses
the site fonts and exposes the labels as text in reading order.

## Badges

| Asset | Purpose | Method | Fonts | License | Accessibility |
| --- | --- | --- | --- | --- | --- |
| `badges/` | README header badges for the license, the CLI's implementation language, and the supported platforms | SVG paths and text written in code; text widths measured from Segoe UI at 11 px and fixed with `textLength`; one style block switches the colors with the browser theme | System sans-serif fallback | Apache-2.0 with the repository | Embedded title; meaningful README alt text; white text at least 4.5:1 on every part |

The badges follow the README header mockup in `logo/mockups/`. The light
platform value is GitHub's current accessible green instead of the mockup's
lighter green, which gave white text a contrast below 4.5:1. The badge files
contain no line breaks, so their hashes are the same in every checkout.

## Canonical sources

| Canonical source | SHA-256 |
| --- | --- |
| `spacesuit-architecture.svg` | `e677d751c1cff56eb7e1b03f1f08c35c12528775d76f537d1d39473d441e6e1d` |
| `spacesuit-architecture-vertical.svg` | `62f18ff6330e86a36fa2405ecdc6a4de409e59a125df068827042d346a1f8ef4` |
| `spacesuit-hero.svg` | `50af9ffb95975e5957c70ab6d4e1a9223eeb85206f98ac5f9a66b6cb0fd00a35` |
| `spacesuit-hero-vertical.svg` | `c2541c98a130f5527c0adbdfee4131536832bb826d91b629f6538a126819436d` |
| `spacesuit-radio.svg` | `01510f629f75a48eb57111e805df5e4f34cc263cd915d52d642a4bdefe3d9be0` |
| `spacesuit-radio-vertical.svg` | `1442aba07759c8179d3664fd458c1817f866b9d1c48cb2003d8f10aa744424cc` |
| `../../site/.vitepress/theme/components/NarrowDiagram.vue` | `37accd6dfe58c74f79e80b3ab99adf242358f7fcd996a8671eac4b4528896de4` |
| `../../site/media/diagrams/spacesuit-on-your-computer-dark.svg` | `f00b91ef855af66a4baea3261aa8c315ea9a9482fa0e2c63c71f5e1875ab24db` |
| `../../site/media/diagrams/spacesuit-on-your-computer-light.svg` | `11367f332c46438f29a5b42878b5c254acbdafdbb2d07776367689f91eeacf42` |
| `../../site/media/diagrams/spacesuit-private-cloud-dark.svg` | `628b12f04cebb9fb3dacc4fd64a323616cea44458d13cbcae0ed4e812d58be3c` |
| `../../site/media/diagrams/spacesuit-private-cloud-light.svg` | `15924009b2ea026986cea9b7cf1b2f0aa769cf2b1f1d422e88311413376ae7c9` |
| `badges/cli-rust.svg` | `6fed9adc46d2e22762d4f532f3fb9d339deccd013b58049836fbf3b519d45890` |
| `badges/license-apache-2.0.svg` | `148d967b7c696e4fa73a3761a79ec9e417b577aa374f31aa5a27cd7d5edebfd4` |
| `badges/runs-on-macos-windows.svg` | `c0cd54434f47315641f034578401f137944a8d9b3eb2aa734fcd5ef81bb5ad6a` |
| `logo/svg/spacesuit-lockup-horizontal-color-reversed.svg` | `c57434270eec830dfc3d4cc99f349546639d6d69247e2eedfe20cc22d788984d` |
| `logo/svg/spacesuit-lockup-horizontal-color.svg` | `ae1f35fd763681fc26bbdb0a24d8a20abb6c7afba69149863f1394b16209bcc7` |
| `logo/svg/spacesuit-lockup-horizontal-grayscale.svg` | `5e8c0a93954aeacb2bdbb1f802e5f5f86fb55ce750c98100bc3dbede3c7f8afc` |
| `logo/svg/spacesuit-lockup-horizontal-mono-dark.svg` | `bd5db17a5e556a31afba1664e84b857a310f7c796ec0d4685f31a64e8a0e7223` |
| `logo/svg/spacesuit-lockup-horizontal-mono-light.svg` | `cf778ee01807bd5b19d307d94402467e4648bc3e5d68e7d16ec6e82fa99eb978` |
| `logo/svg/spacesuit-lockup-stacked-color-reversed.svg` | `1f98f6f6cf47093835b64c15652965c8749f9afda139c1b6c8cd383b8435fdd2` |
| `logo/svg/spacesuit-lockup-stacked-color.svg` | `bf14bb668254c59e1ba8dded127cd003c671177559f7dfe67bbab7e58d28da16` |
| `logo/svg/spacesuit-lockup-stacked-grayscale.svg` | `57544a61203a8203fee22d9167a5cb8bea0b9cafb81eac2b7490960f86f16988` |
| `logo/svg/spacesuit-lockup-stacked-mono-dark.svg` | `299c087a1052b92250ff072f30768bd2a45df057c527d4fbdcf4f6df558f023a` |
| `logo/svg/spacesuit-lockup-stacked-mono-light.svg` | `4e9adf11d231701813fff411591262d194b22ac1406e3621d0b399f068433125` |
| `logo/svg/spacesuit-symbol-color-reversed.svg` | `8eeb45d2539c62893a3d5ad95a7e95bef388a593ea8a5735124310fc0c764ed2` |
| `logo/svg/spacesuit-symbol-color.svg` | `8d25a15a30a9b73b38208989e2c5ac65baac4719c0614cd115040e02e8a4b555` |
| `logo/svg/spacesuit-symbol-grayscale.svg` | `5783a12976afdc595770487d5c14bd7270bd7d1ee656ac40f01a6ab985438de6` |
| `logo/svg/spacesuit-symbol-mono-dark.svg` | `c4643151541c57ad982dce4340be1aafc2f2fdf5fec7d6290fb978515f5ac434` |
| `logo/svg/spacesuit-symbol-mono-light.svg` | `0db51f059c011b0d1c99040a828e09b323f1059ada1f88c07ca358a88e68d5d7` |
| `logo/svg/spacesuit-symbol-small-color-reversed.svg` | `6f18c5db0c8f8510dfb7d151d0f4152cbbd1ff91c7711e04478cfca88e8f3487` |
| `logo/svg/spacesuit-symbol-small-color.svg` | `8f130bce5f9535a7e601da6abd15c62d43144f20b3fe6037776a5da23878d210` |
| `logo/svg/spacesuit-symbol-small-grayscale.svg` | `460151f39b55e7b90b953c5ad737cdb70eba35965b1d3bef3a9732487e8b8006` |
| `logo/svg/spacesuit-symbol-small-mono-dark.svg` | `7fc60d3b1aef7d28da72cf5d0317d6513b578bcd1babcc93e5b23066b54cf954` |
| `logo/svg/spacesuit-symbol-small-mono-light.svg` | `a7904f8ab0dbf1be640b0f4c1b58490b3c8339abbaccd2bb4a48abeed1140f20` |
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
  SVG masters contain only flat-filled paths. Style blocks appear only in
  `logo/favicon/favicon-adaptive.svg` and the three badges, where they switch
  colors with the browser theme.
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
