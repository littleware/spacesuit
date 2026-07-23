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
| `spacesuit-architecture.svg` | `4c6c142d333f831ecb98ae70fd4ebe7f86f857a06970c0b0c31cec555a5b5035` |
| `spacesuit-hero.svg` | `4ccbc0e85f4638521d1ccc368cba80ea47f42700b288d90471594be2c56cb243` |
| `spacesuit-mark.svg` | `66f0a0421543ca594dc577719ed4bf980fa0a253a00a7ed29a45ee2ab6b4f8eb` |

## Verification properties

- Titles, descriptions, and Markdown alt text are meaningful.
- SVGs contain no external resource, script, raster payload, or font link.
- Shape, label, and line style preserve meaning without relying on color.
- Canonical sources remain editable and render legibly in wide and narrow
  README layouts.
- The primary mark is reviewed at 16, 24, 32, 64, and 128 px on light and dark
  backgrounds.
