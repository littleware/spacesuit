# Visual asset provenance

The Spacesuit asset suite is independently authored as editable native SVG
from the [Spacesuit visual brief](visual-brief.md) and the product
documentation in this repository.

The July 2026 redesign established the boundary-and-plane system used across
the mark and all four README illustrations. Its boundary frames, workspace
planes, apertures, routes, instruments, evidence loop, and removable workspace
cartridge were drawn directly as deterministic vector geometry for Spacesuit.

No stock illustration, external image, design template, bundled font, remote
stylesheet, generated raster payload, generative model output, or external
visual reference is part of the suite.

| Asset | Purpose | Method | Accessibility |
| --- | --- | --- | --- |
| `spacesuit-mark.svg` | Primary scalable mark | Three large native SVG shapes form a compact boundary, continuous S path, and mint controlled crossing | Embedded title and description; inspected at 16, 24, 32, 80, and 96 px on light and dark fields |
| `spacesuit-hero.svg` | Complete project environment | Large Bézier boundary, flat workspace-plane facets, five instruments, three declared routes, and one visibly broad authority route | Embedded title and description; the complete relationship survives 720 px rendering without relying on internal labels |
| `spacesuit-shared-work.svg` | Four interfaces using one live state | Four named routes meet four physical apertures and land on one shared workspace plane and service system | Embedded title and description; interface labels, route shapes, and apertures preserve the reading order |
| `spacesuit-fleet.svg` | Independent revisions and clean reusable leases | Three repeated boundary/workspace forms, one contained fault, and one reusable worker with a removable workspace cartridge | Embedded title and description; separation, failure, lease insertion, removal, and verification use geometry as well as color |
| `spacesuit-architecture.svg` | Owner intent becoming verified runtime evidence | Four-step contract sequence with a redacted plan, realized boundary, pass/stop/broad crossings, and evidence return loop | Embedded title and description; sequence labels and distinct route weights preserve the complete proposition |

All assets use system sans-serif and monospace fallbacks and contain no
external runtime dependency. Source files remain plain-text SVG suitable for
review, version control, and editing in general-purpose vector tools.

This redesign replaces the prior instrumented-workcell atlas completely. No
geometry from the earlier asset family remains. Technical-plate headings,
hatching, registration marks, diagram legends, repeated equipment cards, and
literal helmet imagery were retired in favor of large forms and negative
space.

## Visual QA

The canonical SVGs were:

- parsed as UTF-8 XML;
- rendered at their full intrinsic dimensions in a Chromium browser;
- embedded in a neutral preview page and rendered at exactly 720 px width;
- visually inspected for composition, clipping, connector ambiguity, label
  collisions, and unsupported product implications;
- checked for one embedded title, one embedded description, `role="img"`, and
  valid ARIA references;
- scanned for scripts, external links, raster images, fetched fonts, styles,
  gradients, filters, masks, animation, and other active or remote content;
  and
- checked against the palette and semantic color roles defined by the visual
  brief.

The standalone mark was additionally rendered at 16, 24, 32, 80, and 96 px on
light and dark fields. Its root includes `width="256"` and `height="256"` so a
browser's default replaced-element dimensions cannot crop the square mark.

At README width, every primary relationship remains readable. The surrounding
Markdown alt text and each embedded description provide the full explanation
without depending on small text inside the artwork.

## Canonical source hashes

| Canonical source | SHA-256 |
| --- | --- |
| `spacesuit-architecture.svg` | `811fad868883552ac5c59f43234e8dde4b2b8c0362eab42dc8a19189844b85d8` |
| `spacesuit-fleet.svg` | `e90662e0222b2204b9c2d48b7cb48ae487303334790efa0e6c9fc4df181c12f8` |
| `spacesuit-hero.svg` | `448090b1e4cad86c0dec368d1c515ef96201987119a14a778435918eecca6ee5` |
| `spacesuit-mark.svg` | `35cac52d323d314aaa3faf2fed4177d0aab95a1b82fe15744db8f27356d4807b` |
| `spacesuit-shared-work.svg` | `3ddda2922a47156dd2ce131a2ad7f8ab64fa76509eda1a83815ae514d5dad52f` |
