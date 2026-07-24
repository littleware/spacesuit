# Visual asset provenance

All canonical assets in this directory were independently drawn as editable
SVG from the [Spacesuit visual brief](visual-brief.md) and the project's own
product, architecture, and security contracts.

The quality study preceding this direction examined public editorial and
identity work for broad principles such as conceptual compression, disciplined
negative space, flat vector restraint, and system consistency. No external
image was copied, traced, transformed, embedded, or used as source geometry.
No earlier-project visual asset was opened or used.

| Asset | Purpose | Method | Fonts | License | Accessibility |
| --- | --- | --- | --- | --- | --- |
| `spacesuit-mark.svg` | Primary scalable mark | Hand-authored SVG geometry | None | Apache-2.0 with the repository | Embedded title and description; one-color silhouette remains identifiable |
| `spacesuit-hero.svg` | README hero | Hand-authored SVG geometry | None | Apache-2.0 with the repository | Embedded title and description; meaningful README alt text |
| `spacesuit-shared-work.svg` | Shared-environment concept diagram | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; labels and line structure do not rely on color |
| `spacesuit-architecture.svg` | Authority-path concept diagram | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; stopped paths and apertures preserve meaning without color |

Authoring environment: original plain-text SVG geometry edited in a dedicated
Spacesuit documentation worktree. No raster generator, stock illustration,
template, external font, or image-editing package was used.

## Canonical source digests

The SHA-256 values below are regenerated after final visual inspection.

| Canonical source | SHA-256 |
| --- | --- |
| `spacesuit-architecture.svg` | `da550661d133b1053a4a199da89521da35d5b32d627826ddd9a170b7da60e2a3` |
| `spacesuit-hero.svg` | `a405ffc5ad69c3f700c7f09fe382fdd0ddaa6deb7e087f868ae732cd37280d74` |
| `spacesuit-mark.svg` | `1fd341bf1fe52cd2ac251bca601c338f99f5f80da775fa70607d4a980644b08a` |
| `spacesuit-shared-work.svg` | `1fb192256280bf5ad17435a633bcdf491440de24603545bfb6a3eb65d022df7c` |

## Verification properties

- Titles, descriptions, and Markdown alt text communicate the relationship
  shown by each image.
- SVGs contain no external resource, script, raster payload, or font link.
- Shape, label, aperture, and stop-bar treatment preserve meaning without
  relying on color alone.
- Canonical sources remain compact, editable, and legible in wide and
  narrow README layouts.
- The primary mark is reviewed at 16, 24, 32, 64, and 128 px on light and dark
  backgrounds.
