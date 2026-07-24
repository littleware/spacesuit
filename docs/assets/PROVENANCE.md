# Visual asset provenance

All assets in this directory were independently drawn as editable SVG from the
[Spacesuit visual brief](visual-brief.md). No pre-existing product asset,
template, stock illustration, external image, or visual generation reference
was opened or used.

| Asset | Purpose | Method | Fonts | License | Accessibility |
| --- | --- | --- | --- | --- | --- |
| `spacesuit-mark.svg` | Primary scalable mark | Hand-authored SVG geometry | None | Apache-2.0 with the repository | Embedded title and description; shape meaning does not depend on color |
| `spacesuit-hero.svg` | README hero | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful README alt text |
| `spacesuit-architecture.svg` | README architecture explanation | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful README alt text |

Authoring environment: original plain-text SVG geometry edited in a dedicated
Spacesuit documentation worktree from the local visual brief. No raster image
generator, image-editing tool, traced artwork, or external visual reference was
used.

| Canonical source | SHA-256 |
| --- | --- |
| `spacesuit-architecture.svg` | `d09dfd9260c599c871ea687ed18da1ea951f321e4e0dc1043eaa0d329e0ec0e0` |
| `spacesuit-hero.svg` | `fff382f856cb1ce6ecbf193f97db0e4f8190df156333b073e37a3652fa2de4d1` |
| `spacesuit-mark.svg` | `d5c4a8117a3ad0c5bfa2ce64deaf99c561ab7e93ad71628f01527c8c375d963c` |

The hashes are calculated from the LF-normalized bytes stored by Git. A
Windows checkout that converts those files to CRLF will have different raw
working-tree hashes without changing the committed sources.

## Verification properties

- Titles, descriptions, and Markdown alt text are meaningful.
- SVGs contain no external resource, script, raster payload, or font link.
- Shape, label, and line style preserve meaning without relying on color.
- Canonical sources remain editable and render without clipping in wide and
  narrow README layouts. Fine embedded labels are intended for the wide
  rendering; the SVG descriptions and Markdown alt text preserve the
  essential relationships when those labels are scaled down.
- The primary mark is reviewed at 16, 24, 32, 64, and 128 px. The supplied
  color source is used on light or cloud surfaces; dark placements need a
  cloud backing field to preserve the complete outer silhouette.
