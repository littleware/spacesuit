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

Authoring environment: original plain-text SVG geometry edited in a dedicated
Spacesuit documentation worktree from the local visual brief. Raster previews
at full README width, 720 px, true 360 px mobile width, and icon sizes were
produced only for visual quality review. No image generator, traced artwork,
embedded raster payload, or external design asset was used.

| Canonical source | SHA-256 |
| --- | --- |
| `spacesuit-architecture.svg` | `a22dc442ced497cf9ca98544a33f5cc44cb7a636a5d94d20dc5969322d6bb71b` |
| `spacesuit-architecture-vertical.svg` | `ae386548a23cd408d192fd75ff6898445bb22a24eed95e10edb76d3e801e3eb2` |
| `spacesuit-hero.svg` | `e95042d0344fdfab3dc0eba8a9849621d1f728e3b24afce2c75373dc37f9a150` |
| `spacesuit-hero-vertical.svg` | `4cf611e269431d4014d023bdd0d55a45aafa494163ed451fc4972c85a01ef2fb` |
| `spacesuit-mark.svg` | `be59159085668241de798a25bab49582197ee1e8bae24bfd19ea853001cbcb9e` |
| `spacesuit-mark-dark.svg` | `9841f48b7135bb8d9e0c80795ecfc7597bbf534da014346875a82a26655a5684` |
| `spacesuit-radio.svg` | `826704c9c4397eac3331de46927e17ce22d147b3956a24a0164dfe06b509db96` |
| `spacesuit-radio-vertical.svg` | `e72ea2751a335addf6472fa693a3adce4bbbfc06f7e7f9154bd65f56e01c4ef4` |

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
