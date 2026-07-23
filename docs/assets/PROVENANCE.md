# Visual asset provenance

The Spacesuit asset suite is independently authored as editable native SVG
from the [Spacesuit visual brief](visual-brief.md) and the canonical Spacesuit
product documentation. The July 2026 editorial redesign retained the
helmet-and-collar identity while rebuilding the diagrams around a restrained
grid, direct relationships, and explicit capability semantics.

No stock illustration, external image, design template, bundled font, remote
stylesheet, generated raster payload, or external visual reference is part of
the suite.

| Asset | Purpose | Method | Accessibility |
| --- | --- | --- | --- |
| `spacesuit-mark.svg` | Primary scalable mark | Four large native SVG paths with intrinsic square dimensions | Embedded title and description; recognizable at 16–32 px on light and dark fields |
| `spacesuit-hero.svg` | Complete controlled development world | Flat helmet boundary, direct workspace hierarchy, and explicit connection ports | Embedded title and description; primary relationship remains legible at 50% width |
| `spacesuit-cockpits.svg` | Interface and mode comparison | Two-by-two editorial comparison grid with literal entry commands | Embedded title and description; DOM order matches visual reading order |
| `spacesuit-shared-work.svg` | Direct human-and-Codex collaboration | One `/workspace + Git` field connected directly to both interfaces and shared services | Embedded title and description; no broker or synchronization layer is implied |
| `spacesuit-fleet.svg` | Independent environments and optional automation | Repeated revision-state geometry plus lease/run/destroy/reset/verify flow | Embedded title and description; fault and automation semantics use labels as well as color |
| `spacesuit-connections.svg` | Declared, broad, and denied capability paths | Solid grants, coral broad grant, and dashed paths stopped at the capability gate | Embedded title and description; line style, stop marks, width, and labels reinforce color |
| `spacesuit-architecture.svg` | Canonical control and evidence path | Four-stage contract/plan/environment/verification pipeline with admission and enforcement-loss loops | Embedded title and description; large numbered stages preserve reading order |

All assets use system sans-serif and monospace fallbacks and contain no
external runtime dependency. Source files remain plain-text SVG suitable for
review and version control.

## Visual QA

The canonical SVGs were:

- parsed as XML;
- rendered at their full viewBox dimensions in a browser;
- rendered and visually inspected at approximately 50% documentation width;
- checked for clipping, connector ambiguity, label collisions, and unsupported
  state implications;
- checked for embedded title and description elements;
- scanned for gradients, filters, scripts, external links, raster images,
  animations, and `READY` badges; and
- compared on light and dark fields where applicable.

The standalone mark was additionally rendered at 16, 24, and 32 px on light
and dark backgrounds. Its root includes `width="256"` and `height="256"` so a
browser's default replaced-element dimensions cannot crop the square mark.

The 50% renders preserve every primary title, main relationship, mode name,
revision identity, grant outcome, and architecture stage. Small supporting
copy remains secondary and is duplicated by embedded descriptions and adjacent
documentation.

## Canonical source hashes

| Canonical source | SHA-256 |
| --- | --- |
| `spacesuit-architecture.svg` | `5396ef4e27e92a38756c557fd9f1624bf5eb31c11d871903e53f150c5ec4722f` |
| `spacesuit-cockpits.svg` | `4aff5a2d03eee71c345dcc05e2f21a35c6e8a0a0fb3e46ba6708c66ce5720e2c` |
| `spacesuit-connections.svg` | `489f6db369576ae4fdf1f3fdc672c654c2981702388dca0671720aeed73263b8` |
| `spacesuit-fleet.svg` | `8da0b5310acf51d54143cedaaafe09724d88c2dbe0c662933832c4d4e4d66a3f` |
| `spacesuit-hero.svg` | `9b75f7e82dfa697e391b732d535af4f2fcc265b82a4a5f75997204efdcb5831b` |
| `spacesuit-mark.svg` | `1430fd0b4b35da2a4760f418a9413714ab91507d6374675b1b6c4073366ec8a1` |
| `spacesuit-shared-work.svg` | `fe520e4bf188ee2301c7925c8bb70b83700815cf909e9e5797ed5caa96a5c6ac` |
