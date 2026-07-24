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
| `spacesuit-hero.svg` | README hero | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful README alt text |
| `spacesuit-hero-mobile.svg` | Narrow-layout README hero | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; shares the README hero alt text |
| `spacesuit-architecture.svg` | README architecture explanation | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful README alt text |
| `spacesuit-architecture-mobile.svg` | Narrow-layout architecture explanation | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; shares the README architecture alt text |

Authoring environment: original plain-text SVG geometry edited in a dedicated
Spacesuit documentation worktree from the local visual brief. Raster previews
at full README width, 720 px, true 360 px mobile width, and icon sizes were
produced only for visual quality review. No image generator, traced artwork,
embedded raster payload, or external design asset was used.

| Canonical source | SHA-256 |
| --- | --- |
| `spacesuit-architecture.svg` | `99bb39cca7db8b47ca0a4ee3ef1432c2de9ffe058599dd41c5859cb9f1001837` |
| `spacesuit-architecture-mobile.svg` | `aafff3e3de7d696ee3f987c150cc84eff4ea88e7974bdea5b9c1e6c7559c4a11` |
| `spacesuit-hero.svg` | `0441a36100a03e3493e7c0d306ab9a46f3f39acd32d1faca92c2688255c8fa79` |
| `spacesuit-hero-mobile.svg` | `93818480135e81a34d6888b7f621ae53b0158e057585b6ad7b758bb1ab3c2211` |
| `spacesuit-mark.svg` | `275f9f22a47ad230ac4a8ca65aa0cfaf73fb36995d09f77d6586a014f4dcc7bf` |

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
  wide and narrow compositions preserve the hierarchy and essential labels at
  their intended README sizes.
- The primary mark is reviewed at 16, 24, 32, 64, 96, 128, and its 160 px
  README placement on light and dark fields. A cloud backing field may be used
  when a dark placement needs stronger outer-silhouette contrast.
