# Visual asset provenance

All assets in this directory were independently drawn as editable SVG from the
[Spacesuit visual brief](visual-brief.md). No pre-existing product asset,
template, stock illustration, external image, or visual generation reference
was opened or used.

| Asset | Purpose | Method | Fonts | License | Accessibility |
| --- | --- | --- | --- | --- | --- |
| `spacesuit-mark.svg` | Primary scalable mark | Hand-authored SVG geometry | None | Apache-2.0 with the repository | Embedded title and description; shape meaning does not depend on color |
| `spacesuit-hero.svg` | README hero | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; meaningful README alt text |
| `spacesuit-cockpits.svg` | README cockpit choices | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; connection styles distinguish interactive and headless paths |
| `spacesuit-shared-work.svg` | README live collaboration scene | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; labels and shared geometry carry the relationship |
| `spacesuit-fleet.svg` | README parallel-work scene | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; labels and icons distinguish ready and contained-failure states |
| `spacesuit-connections.svg` | README capability-boundary cutaway | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description; caps, checks, widths, labels, and color jointly express posture |
| `spacesuit-architecture.svg` | Detailed architecture concept | Hand-authored SVG geometry and text | System sans/monospace fallback | Apache-2.0 with the repository | Embedded title and description |

Authoring environment: original plain-text SVG geometry edited in a dedicated
Spacesuit documentation worktree from the local visual brief. No raster image
generator, image-editing tool, traced artwork, or external visual reference was
used. Every README illustration was rendered directly from its canonical SVG
and inspected at wide and narrow documentation widths.

| Canonical source | SHA-256 |
| --- | --- |
| `spacesuit-architecture.svg` | `d09dfd9260c599c871ea687ed18da1ea951f321e4e0dc1043eaa0d329e0ec0e0` |
| `spacesuit-cockpits.svg` | `f31f5b68567ba0f802c7e8797ab0251334a107a09d259825b7345edf736fe1e7` |
| `spacesuit-connections.svg` | `4ec20589bf5ae05c781222d4791c7edc658f3111e8696aa7439aee328c580dc2` |
| `spacesuit-fleet.svg` | `09c072198ee470e67d57dc3767ea3e6d638e3f58501bfe94e38983f59a847552` |
| `spacesuit-hero.svg` | `95b8aa3e4956efe23220cf3f10834f8241f1262acd35f539a3d4960cc5077dc3` |
| `spacesuit-mark.svg` | `d5c4a8117a3ad0c5bfa2ce64deaf99c561ab7e93ad71628f01527c8c375d963c` |
| `spacesuit-shared-work.svg` | `7d0f9aeb128dfa9c76cf9d5fc3857075f16f7854cdd37d2c0796e503ded6459c` |

## Verification properties

- Titles, descriptions, and Markdown alt text are meaningful.
- SVGs contain no external resource, script, raster payload, or font link.
- Shape, label, and line style preserve meaning without relying on color.
- Canonical sources remain editable and render legibly in their intended wide
  and narrow documentation layouts.
- The primary mark is reviewed at 16, 24, 32, 64, and 128 px on light and dark
  backgrounds.
