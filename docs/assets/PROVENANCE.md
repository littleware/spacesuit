# Visual asset provenance

All canonical assets in this directory were independently drawn as editable
SVG from the [Spacesuit visual brief](visual-brief.md) and the project's own
product, architecture, and security contracts.

The quality study preceding this direction examined public editorial and
identity work for broad principles such as conceptual compression, disciplined
negative space, flat vector restraint, and system consistency. No external
image was copied, traced, transformed, embedded, or used as source geometry.
The branch's original Spacesuit artwork was reviewed only to recover its own
dark field, cyan tether, protected-volume, and explicit-port concepts; every
shape in the current system was redrawn from a new construction. No visual
asset from a predecessor or earlier project was opened or used.

| Asset | Purpose | Method | Fonts | License | Accessibility |
| --- | --- | --- | --- | --- | --- |
| `spacesuit-mark.svg` | Primary scalable mark | Hand-authored SVG geometry | None | Apache-2.0 with the repository | Embedded title and description; asymmetric shell remains identifiable at favicon scale |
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
| `spacesuit-architecture.svg` | `a1f0efd45a49d80f8e1ce8134f2dbe71899e124fae5b3e20e87e89367422798a` |
| `spacesuit-hero.svg` | `00af386f3a554dbb671264eaa54e718ab47f09f55fa3965d160ae178c9b50a3b` |
| `spacesuit-mark.svg` | `d6e58e44b6d4d16316dd10969e68f07c2c4895ea44369ab63cc0a970ce787780` |
| `spacesuit-shared-work.svg` | `40e097cd44c4ae1dcf632e908b505647f00beab73db7d0c8db671cff9f77208f` |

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
