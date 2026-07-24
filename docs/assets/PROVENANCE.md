# Visual asset provenance

The Spacesuit asset suite is independently authored as editable native SVG
from the [Spacesuit visual brief](visual-brief.md) and the product documentation
in this repository.

The July 2026 redesign replaced the earlier diagram-card system with an
original instrumented-workcell atlas. Its shell sections, workspace rails,
equipment bays, apertures, keyed feedthroughs, inspection traces, and
lease-workspace cartridges were drawn directly as deterministic vector
geometry for Spacesuit.

No stock illustration, external image, design template, bundled font, remote
stylesheet, generated raster payload, generative model output, or external
visual reference is part of the suite.

| Asset | Purpose | Method | Accessibility |
| --- | --- | --- | --- |
| `spacesuit-mark.svg` | Primary scalable mark | Five large native SVG shapes form an asymmetric pressure shell, technical visor, rising workspace rail, and angular collar | Embedded title and description; inspected at 16, 24, and 32 px on light and dark fields |
| `spacesuit-hero.svg` | Complete project workcell | Curved pressure-shell cutaway with one sweeping workspace rail, physical editor/agent/application/data modules, three keyed tethers, and one visibly broad grant | Embedded title and description; core scene and all callouts remain legible at 720 px |
| `spacesuit-shared-work.svg` | Four interfaces using one live state | Top-down workcell section with four distinct apertures connected directly to one workspace bus and service system | Embedded title and description; each aperture uses a visible label and distinct geometry |
| `spacesuit-fleet.svg` | Independent revisions and clean reusable leases | Three separate revision cells, one contained fault, and a fresh workspace cartridge inserted into and removed from reusable capacity | Embedded title and description; fault, isolation, publication, removal, and inspection use geometry and labels as well as color |
| `spacesuit-architecture.svg` | Owner intent becoming verified runtime evidence | Exploded contract/template/workcell/inspection layers with a magnified feedthrough section and evidence-controlled admission | Embedded title and description; numbered layers and PASS/STOP/BROAD outcomes preserve reading order |

All assets use system sans-serif and monospace fallbacks and contain no
external runtime dependency. Source files remain plain-text SVG suitable for
review and version control.

Two redundant assets from the prior system were retired in this redesign:
the separate interface matrix was merged into `spacesuit-shared-work.svg`, and
the separate capability-gate panel was merged into
`spacesuit-architecture.svg`.

## Visual QA

The canonical SVGs were:

- parsed as UTF-8 XML;
- rendered at their full viewBox dimensions in a browser;
- rendered and visually inspected at approximately 720 px README width;
- checked for clipping, connector ambiguity, label collisions, and unsupported
  state implications;
- checked for one embedded title, one embedded description, `role="img"`, and
  valid ARIA references;
- scanned for gradients, filters, scripts, external links, raster images,
  animations, and other active or remote content; and
- checked against the five-color palette defined by the visual brief.

The standalone mark was additionally rendered at 16, 24, and 32 px on light
and dark backgrounds. Its root includes `width="256"` and `height="256"` so a
browser's default replaced-element dimensions cannot crop the square mark.

At README width, every primary relationship and label remains readable. Fine
manual registration marks and section hatching are deliberately secondary;
the complete explanation is also present in each embedded description and the
adjacent Markdown.

## Canonical source hashes

| Canonical source | SHA-256 |
| --- | --- |
| `spacesuit-architecture.svg` | `84365c20fdfc26181b7de448b18d84de23034bc8a1c13484c8d0315f13e8cc21` |
| `spacesuit-fleet.svg` | `aedc4c667aa334df6886ea9d569cf0f2ad63b7d814a3e7a44b5b7cf7fcc511af` |
| `spacesuit-hero.svg` | `c5004dbaac53bfb38bf391c3c63000f1c03a1daf94427fa2efc9470a59d25fe8` |
| `spacesuit-mark.svg` | `d27aa6197f2e665bed308ed13354bf41110999e1dc281ae43f5a10c144694ea5` |
| `spacesuit-shared-work.svg` | `32282d37f678ff046748d5837adfe3f4d69f3b51b5bca13518ea3c081e7ac378` |
