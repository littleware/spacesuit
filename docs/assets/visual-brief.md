# Spacesuit visual brief

## Communication goal

Spacesuit should look like serious development infrastructure with unusually
good product taste: capable, local, controlled, and calm.

The visual story has four beats:

1. a project receives a complete working environment, not a thin checkout;
2. people and agents can enter the same live workspace in several ways;
3. independent environments can run in parallel without crossed state; and
4. declared access becomes a realized boundary that is verified before work is
   admitted.

The illustrations should communicate those ideas in one glance and still feel
distinctive when seen without the surrounding copy.

## Creative direction: boundary and plane

The suite is built from two signature forms.

The **boundary** is a continuous frame around a complete working system. It is
quiet, substantial, and interrupted only by deliberate apertures. It is not a
container icon, a security badge, a literal spacecraft, or a piece of
protective armor.

The **workspace plane** is a mint, slightly dimensional surface that carries
source, tools, services, tests, and state together. It passes through the
illustrations as the stable place where work happens. Flat facets provide
depth without gradients, lighting effects, or faux realism.

The name Spacesuit is expressed through the idea of a useful working volume
with controlled crossings. The artwork does not need helmets, astronauts,
missions, stars, or other literal space imagery.

## Visual vocabulary

- **Boundary frame** — the outer capability boundary for one environment.
- **Workspace plane** — the live repository and working state.
- **Instrument** — a large, simple form for tools, tests, applications, or
  data services.
- **Aperture** — a real interruption in the boundary where an interface or
  grant enters.
- **Declared route** — a fine mint connection that passes through an aperture.
- **Stop** — a coral bar that physically ends an undeclared route.
- **Broad authority** — a deliberately heavy coral route that stays visually
  different from a narrow grant.
- **Evidence loop** — a mint return path that verifies realization before
  admission.
- **Workspace cartridge** — a removable plane inserted into reusable worker
  capacity for exactly one lease.

Shape, line weight, and placement carry these meanings along with color.

## Core mark

The mark is a compact boundary containing one continuous S-shaped path. A mint
segment marks the controlled crossing at its center.

It must:

- remain immediately recognizable at 16, 24, and 32 pixels;
- use one strong silhouette with no peripheral detail;
- work on light and dark fields;
- avoid a literal helmet, character, shield, padlock, or swoosh; and
- share the dark boundary, paper path, and mint signal colors used by the
  illustration family.

## Graphic language

- Build every illustration around one dominant form and one clear proposition.
- Use large Bézier shapes, exact apertures, consistent radii, and generous
  negative space.
- Use flat color facets for depth; never use gradients, shadows, glows, blur,
  or simulated lighting.
- Keep structural lines thin and boundary or broad-authority lines visibly
  heavier.
- Use text only for interface names, literal paths, short state labels, and
  the four-step contract sequence.
- Let the README heading carry the illustration title.
- Keep decorative detail out. Every node, line, break, and color change must
  explain a product relationship.
- Alternate dark and light fields to create rhythm through the README.

Avoid technical-plate furniture, registration marks, hatching, diagram
legends, dashboard cards, fake windows, decorative microtext, repeated title
bars, generic network nodes, mascots, and security theater.

## Palette

| Token | Value | Purpose |
| --- | --- | --- |
| Space | `#08111E` | Dark field |
| Ink | `#0B1422` | Strong structure and text |
| Structure | `#253246` | Secondary structure |
| Paper | `#F4F7F5` | Light field and high-contrast linework |
| Signal mint | `#35D7C3` | Workspace, declared routes, and evidence |
| Proof coral | `#FF6B63` | Stops, faults, and broad authority |

Derived surface and signal tints are allowed for flat facets and accessible
contrast: deep panels, slate labels, cloud interiors, mint highlights, and
mint shaded edges. Meaning never depends on hue alone.

## Typography

Use the reader's system sans-serif stack. Use the system monospace stack only
for literal paths, configuration filenames, and revision identifiers.

At canonical width:

- sequence and interface labels are 18–22 px;
- supporting labels are 14–18 px;
- literal paths are 18–27 px; and
- no essential relationship depends on small text inside an image.

The surrounding Markdown and embedded SVG description carry the complete
explanation.

## Asset roles

- `spacesuit-mark.svg` — compact boundary/S identity.
- `spacesuit-hero.svg` — one complete working system on a workspace plane,
  held inside a boundary with narrow grants and visibly broad authority.
- `spacesuit-shared-work.svg` — four interfaces entering through four
  apertures and landing on one live workspace and service system.
- `spacesuit-fleet.svg` — three independent revision environments, one local
  failure, and a reusable worker receiving a fresh workspace cartridge.
- `spacesuit-architecture.svg` — declare, resolve, realize, and verify;
  declared, denied, and broad boundary crossings remain visibly distinct.

The README uses the four illustrations as a sequence. Detailed matrices and
configuration belong in the handbook.

## Responsive and accessible rendering

- Every SVG uses a responsive `viewBox`, embedded title and description,
  `role="img"`, and explicit ARIA references.
- The main proposition remains legible at a 720 px documentation width.
- The mark is inspected at 16, 24, 32, 80, and 96 px on light and dark fields.
- DOM order follows the intended visual reading order.
- Markdown alt text describes the relationship, not the filename.
- Color is reinforced by apertures, line weight, stops, and physical
  separation.
- No external image, font, stylesheet, script, raster payload, filter,
  gradient, mask, animation, or network resource is embedded.

## Tone

Modern, exact, and quietly compelling. The work should feel drawn as a coherent
vector identity, not assembled from diagram components and not decorated to
look technical. Spacesuit enables ambitious development while staying honest
about every connection beyond the boundary.
