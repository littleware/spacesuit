# Spacesuit visual brief

## Communication goal

Spacesuit should feel like a serious piece of development equipment: capable,
local, inspectable, and unusually generous about the work it enables.

The visual story has four beats:

1. a project receives a complete working environment, not a thin sandbox;
2. humans and agents can enter that same live environment in several ways;
3. many independent environments can work in parallel without crossed state;
   and
4. only owner-declared connections cross the boundary, with runtime evidence
   returning before work is admitted.

The illustrations should make the reader want that experience before asking
them to study the architecture.

## Creative direction: instrumented workcell atlas

Each environment is drawn as an instrumented laboratory workcell in
orthographic section. It is neither a generic container nor a literal
spacecraft. The shell is the operating boundary, its interior bays are the
actual development system, and its keyed feedthroughs are the only paths to
host or external resources.

The reference is a well-used aerospace or industrial field manual: decisive
geometry, a limited ink system, section hatching, direct leader lines, and
enough physical logic that the illustration rewards a second look. It is not a
dashboard, product screenshot, flowchart, or decorative sci-fi scene.

The suite uses a small vocabulary:

- **workcell shell** — one project's controlled outer boundary;
- **workspace rail** — the shared `/workspace + Git` state used directly by
  human and agent interfaces;
- **equipment bay** — tools, tests, application processes, or data services;
- **aperture** — an interface entering the existing workcell;
- **keyed feedthrough** — one declared path across the boundary;
- **cap** — an undeclared path that stops at the boundary;
- **inspection trace** — observed runtime evidence returning to admission;
- **workspace cartridge** — fresh lease-scoped work inserted into reusable
  compute or service capacity.

Geometry, line weight, and labels carry these meanings along with color.

## Core mark

The mark is a compact helmet/workcell symbol with an open visor and collar. It
represents a complete place in which work can happen, not armor, a mascot, or
an invulnerability claim.

Use no more than five large shapes. The silhouette must remain recognizable at
16, 24, and 32 pixels, with no side appendage or detail that becomes visual
noise. It should share the shell, visor, and signal colors used by the atlas
plates without reproducing their internal detail.

## Graphic language

- Use orthographic cutaways, exploded assemblies, curved routing, and
  asymmetric compositions instead of rows of cards.
- Alternate full-bleed carbon plates with warm technical-paper plates to give
  the README rhythm.
- Use sparse 45-degree hatching only where a cut boundary or removable module
  needs physical emphasis.
- Use three stroke weights: fine annotation, normal relationship, and heavy
  boundary or broad authority.
- Keep labels outside the object when possible and connect them with simple
  leader lines.
- Give each illustration one dominant proposition and one visual surprise.
- Keep visible text to roughly six to ten large labels per plate. Put the full
  explanation in the accessible description and surrounding Markdown.
- Use monospace only for literal paths, commands, revision IDs, and
  configuration filenames.
- Coral is not decoration. It marks a fault, denied path, enforcement loss, or
  deliberately broad authority.

Avoid rounded dashboard canvases, nested cards, repeated title bars, fake
status widgets, faux product UI, generic network nodes, gradients, glows,
shadows, glossy depth, star fields, planets, astronauts, mascots, padlock
shorthand, and decorative microtext.

## Palette

| Token | Value | Purpose |
| --- | --- | --- |
| Carbon | `#0A111B` | Primary dark field and strongest structure |
| Deep slate | `#243347` | Interior equipment, secondary structure, dark paper ink |
| Warm paper | `#F1EFE8` | Light plate and high-contrast text |
| Signal cyan | `#19BBC4` | Shared workspace, declared path, and inspection evidence |
| Proof coral | `#FF6257` | Fault, stop, enforcement loss, or broad authority |

Tints may be derived from these tokens only when needed for legibility.
Meaning must never depend on hue alone.

## Typography

Use the reader's system sans-serif stack. Use the system monospace stack only
for literal project artifacts.

At canonical width:

- primary callouts are 24–32 px;
- object labels are 18–24 px;
- plate keys are 15–18 px with restrained tracking; and
- no essential visible label is smaller than 15 px.

The README heading supplies each illustration's title. Do not repeat that
heading as a large title inside the SVG.

## Asset roles

- `spacesuit-mark.svg` — the small helmet/workcell identity.
- `spacesuit-hero.svg` — one complete workcell in section: workspace rail,
  human and agent bays, tools, application, tests, services, and deliberately
  keyed external connections.
- `spacesuit-shared-work.svg` — four interface apertures entering one live
  workcell and using one workspace and service system directly.
- `spacesuit-fleet.svg` — independent revision workcells, a contained fault,
  and a separate reusable chassis receiving and removing a fresh lease
  workspace.
- `spacesuit-architecture.svg` — the technical finale: owner contract,
  redacted plan, realized workcell, keyed feedthrough detail, inspection
  evidence, and fail-closed admission.

The README uses these four plates as a sequence. Detailed matrices belong in
the handbook, not inside the illustration suite.

## Responsive and accessible rendering

- Every SVG uses a responsive `viewBox`, embedded title and description,
  `role="img"`, and explicit ARIA references.
- The main relationship must remain legible at a 600 px documentation width.
- Primary labels must survive approximately 50% rasterization without overlap
  or clipping.
- DOM order should follow the visual reading order.
- Markdown alt text describes the relationship rather than repeating the
  filename or nearby heading.
- Color is reinforced by shape, label, line weight, hatching, or a physical
  stop.
- No external image, font, stylesheet, script, raster payload, filter,
  gradient, or animation is embedded.

## Tone

Confident, useful, and a little adventurous. Spacesuit makes powerful
development feel possible while remaining exact about what crosses the
boundary. The art should feel authored by an engineer with excellent taste,
not generated by a design trend or decorated with security theater.
