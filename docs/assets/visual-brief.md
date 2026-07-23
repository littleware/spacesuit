# Spacesuit visual brief

## Communication goal

Spacesuit should look like a serious technical product: capable, calm, local,
and exact about authority. The visual system must make three ideas legible at a
glance:

1. a complete development environment can give human and agent workflows room
   to operate;
2. owner-authored configuration is the sole source of connections outside that
   environment; and
3. runtime claims are inspected and actively verified rather than inferred.

The diagrams explain product relationships. They are not imagined screenshots
or decorative scenes.

## Core mark

The mark is a compact technical helmet with an open collar. It represents one
self-contained development world, not armor, a mascot, or an invulnerability
claim.

The mark uses four large shapes: shell, visor field, visor signal, and collar.
The cyan outline preserves recognition on light and dark surfaces. It must
remain clear at 16, 24, 32, 64, and 128 pixels without relying on internal
detail.

The helmet form appears only in the mark and hero. Every other asset uses
editorial grids, rules, and direct relationship diagrams so the metaphor never
becomes repetitive.

## Graphic language

- A crisp grid with aligned edges and a small number of strong horizontal
  rules.
- Generous negative space around titles, labels, and relationship lines.
- Flat fields, square or lightly rounded outer canvases, and no depth effects.
- Direct connectors with clear endpoints; dashed lines denote a path that does
  not cross.
- Large labels that remain useful after Markdown scaling.
- Monospace only for literal commands, paths, and configuration filenames.
- Risk coral appears only for a broad grant, denied path, fault, or enforcement
  loss.
- Light and dark canvases may alternate, but the same line weights, type scale,
  and semantics apply.

Avoid gradients, glows, shadows, glossy panels, dashboard chrome, decorative
star fields, fake status widgets, anthropomorphic agents, cute AI imagery,
padlock shorthand, and miniature explanatory text.

## Palette

| Token | Value | Purpose |
| --- | --- | --- |
| Ink | `#0B1220` / `#111D2E` / `#314157` | Primary dark field, text, and dark structural rules |
| Cyan | `#21B8C7` | Controlled path, focus, and active relationship |
| Slate | `#52667E` / `#8EA0B6` / `#C8D2DE` | Secondary text and light structural lines |
| Paper | `#F6F8FB` / `#FFFFFF` | Light canvas and high-contrast text |
| Risk coral | `#F05F55` / `#FFF2F0` | Broad authority, denial, fault, or enforcement loss |

Ink, cyan, and slate are the core colors. Paper is the neutral surface. Coral
is the single exceptional accent and must stay sparse.

## Typography

Use the reader's system sans-serif stack. Use the system monospace stack only
for commands, paths, and filenames. No font is bundled or fetched.

At canonical width:

- diagram titles are 30–34 px;
- primary labels are 21–29 px;
- supporting labels are 17–19 px; and
- uppercase category labels are 14–16 px with increased tracking.

Do not encode essential meaning only in small uppercase labels.

## Asset roles

- `spacesuit-mark.svg` — the simplified helmet-and-collar identity.
- `spacesuit-hero.svg` — the only metaphorical scene: one complete controlled
  project environment with a directly shared workspace and visible configured
  boundary crossings.
- `spacesuit-cockpits.svg` — a precise two-by-two comparison of native Codex,
  VS Code, an in-environment CLI, and headless automation, all converging on
  the same environment.
- `spacesuit-shared-work.svg` — human and Codex interfaces using
  `/workspace + Git` directly, with the same browser, application, database,
  and tests beneath it.
- `spacesuit-fleet.svg` — an abstract inventory of independent revisions and
  state, plus a separate optional flow that leases a worker, runs bounded work,
  destroys the fresh lease workspace, resets reusable layers, and verifies
  them before reuse.
- `spacesuit-connections.svg` — explicit declared grants crossing the
  capability gate, an honestly broad engine grant, and undeclared paths
  stopping at the boundary.
- `spacesuit-architecture.svg` — the canonical technical story:
  owner contract → redacted plan → managed environment → active verification
  evidence, with evidence controlling admission and enforcement loss closing
  gates.

Each asset owns one proposition. No asset should restate another asset's whole
composition.

## Responsive and accessible rendering

- Every SVG uses a responsive `viewBox`, embedded title and description, and
  no fixed external dependency.
- Relationships must remain understandable at a 600 px documentation width.
- At narrower widths the composition may become an overview, but primary
  titles and the main relationship must remain recognizable.
- Dense inventories use repeated geometry and a reading order that matches the
  DOM order.
- Markdown alt text describes the relationship rather than the filename.
- Color is reinforced by labels, line style, width, or an explicit stop mark.
- No external image, font, stylesheet, script, raster payload, filter, or
  animation is embedded.

## Tone

Precise, optimistic, and workmanlike. Spacesuit reduces and reports authority;
it does not promise a sealed or perfect boundary. The imagery should make
capability and restraint feel complementary rather than punitive.
