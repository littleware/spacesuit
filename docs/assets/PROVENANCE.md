# Visual asset provenance

All assets in this directory were independently drawn as editable SVG from the
[Spacesuit visual brief](visual-brief.md). No pre-existing product asset,
template, stock illustration, generated image, traced geometry, or third-party
source material is included.

Public developer-tool READMEs were reviewed as editorial quality benchmarks:
art should explain the product, one visual grammar should span the complete
asset family, and the opening should move from proposition to proof quickly.
No benchmark image was used as an SVG input, traced, remixed, transformed, or
copied for composition, geometry, palette, type, or iconography.

| Asset | Purpose | Method | Fonts | License | Accessibility |
| --- | --- | --- | --- | --- | --- |
| `spacesuit-mark.svg` | Primary scalable mark | Hand-authored SVG geometry | None | Apache-2.0 with the repository | Embedded title and description; shape meaning does not depend on color |
| `spacesuit-mark-dark.svg` | Dark-theme mark placement | Exact primary-mark geometry over one hand-authored cloud backing field | None | Apache-2.0 with the repository | Embedded title and description; backing preserves the complete silhouette on dark surfaces |
| `spacesuit-hero-vertical.svg` | Narrow Mission Control documentation overview | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful documentation alt text |
| `spacesuit-hero.svg` | Wide Mission Control documentation overview | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description |
| `spacesuit-architecture-vertical.svg` | Narrow architecture documentation explanation | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful documentation alt text |
| `spacesuit-architecture.svg` | Wide architecture documentation explanation | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description |
| `spacesuit-radio-vertical.svg` | Narrow Radio documentation topology | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful documentation alt text |
| `spacesuit-radio.svg` | Wide Radio documentation topology | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description |

Authoring environment: original plain-text SVG geometry edited inside the
Spacesuit repository from the local visual brief. Raster previews
at full README width, 720 px, true 360 px mobile width, and icon sizes were
produced only for visual quality review. No image generator, traced artwork,
embedded raster payload, or external design asset was used.

| Canonical source | SHA-256 |
| --- | --- |
| `spacesuit-architecture.svg` | `2bb3845515cc270764f9fa134a1baef8807869cf71d8a34401f95374aac54585` |
| `spacesuit-architecture-vertical.svg` | `d5e0d941a2695fdc19fc733e9801f9a0a3aef21989d86e2d5ba986ffb1adc7d5` |
| `spacesuit-hero.svg` | `a2209eec3bb678c0f881edcd0f772402ec0081ef3b58acf83cbe7969ab14a6c0` |
| `spacesuit-hero-vertical.svg` | `8c245334242948f966043fa5509d6e4d5f426f0ce8bba811f56dc7fb1c46c0fa` |
| `spacesuit-mark.svg` | `be59159085668241de798a25bab49582197ee1e8bae24bfd19ea853001cbcb9e` |
| `spacesuit-mark-dark.svg` | `9841f48b7135bb8d9e0c80795ecfc7597bbf534da014346875a82a26655a5684` |
| `spacesuit-radio.svg` | `20359c57233568126b454ed71bd447e4fa772e7cd4be07008f9e3436c351d60f` |
| `spacesuit-radio-vertical.svg` | `6aa2798a11e59e034713eda925aa807da75ca24fc87121643b80f43d43cc5cf6` |

The hashes are calculated from the LF-normalized bytes stored by Git. A
Windows checkout that converts those files to CRLF will have different raw
working-tree hashes without changing the committed sources.

## Verification properties

- Titles, descriptions, and Markdown alt text are meaningful.
- SVGs contain no external resource, script, raster payload, or font link.
- SVGs use flat fields and strokes with no gradient, filter, glow, shadow, or
  animation dependency.
- Shape, label, and line style preserve meaning without relying on color.
- Canonical sources remain editable and render without clipping. Responsive
  wide and narrow compositions preserve the hierarchy and essential labels in
  their focused documentation contexts.
- The transparent primary mark is reviewed at 16, 24, 32, 64, 96, 128, its
  360 px README placement, and 2000 px seam-inspection size. The dark-theme
  placement repeats the exact mark paths over a cloud backing field and is
  reviewed at 360 px on a `#0d1117` field.
