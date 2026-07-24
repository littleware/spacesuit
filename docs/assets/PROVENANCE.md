# Artwork provenance

## Ownership and license

The Spacesuit visual system and all SVG source in this directory are original
first-party work for this repository. They are licensed with the repository
under Apache-2.0. No stock artwork, icon set, font file, earlier-project asset,
traced geometry, or third-party graphic is included.

## Creation record

The current set was independently authored on 2026-07-24 as editable SVG/XML
with OpenAI Codex. The working instruction was to create a new mark, hero, and
two explanatory diagrams from Spacesuit's product contract, without opening or
using the repository's prior artwork.

Design inputs were limited to:

- the Spacesuit product scope and README copy;
- the local-interface/environment-harness boundary;
- the hierarchical capability and fail-closed admission model; and
- general design research on systems-native visual identity.

The relevant public research references were:

- [Pentagram — Oxide](https://www.pentagram.com/work/oxide/story)
- [Oxide Computer Company](https://oxide.computer/)

Those references informed general principles—derive identity from native
technical notation, treat diagrams as first-class brand material, and use a
strict reusable grammar. No Oxide mark, glyph, diagram, composition, wording,
or exact color specification was copied or used as a tracing or generation
reference.

No raster image-generation model was used. The SVG geometry, symbols, layouts,
labels, palette, and source code were created directly for Spacesuit.

## Asset manifest

| Asset | Source | Purpose | View box |
| --- | --- | --- | --- |
| `spacesuit-mark.svg` | Editable SVG | Primary mark; small-icon source | `0 0 64 64` |
| `spacesuit-hero.svg` | Editable SVG | README visual thesis | `0 0 1440 760` |
| `spacesuit-shared-work.svg` | Editable SVG | Several interfaces, one environment | `0 0 1440 720` |
| `spacesuit-architecture.svg` | Editable SVG | Declare/compile/realize/verify admission path | `0 0 1440 720` |

## Fonts and symbols

SVG text uses the portable system stack
`ui-monospace, SFMono-Regular, Consolas, monospace`. No font binary is bundled
or converted to outlines. All interface and component symbols are original
path or primitive geometry assembled in the SVG sources; they are not copied
from product logos or icon libraries.

## Color and export

The canonical palette and usage rules are recorded in
[`visual-brief.md`](visual-brief.md). SVGs use solid sRGB colors, no raster
embeds, no filters, no gradients, and no external resources. Stroke and text
sizes are designed for the declared view box and README display width.

## Verification

The current sources were checked for:

- well-formed XML;
- accessible `title` and `desc` elements;
- absence of external image/font dependencies;
- mark legibility at 16–96 px on light and dark fields;
- full-set rendering at a 980 px README content width;
- label overlap, clipping, and route/boundary consistency; and
- repository whitespace and link integrity.

README alt text carries the essential explanation. Small labels inside the
diagrams reinforce structure but are not the sole source of product meaning.
