# Spacesuit visual system

## Direction: controlled topology

Spacesuit is not depicted as a helmet, astronaut, shield, or sealed box. Its
identity comes from the product's own operating language: one complete working
system, several legitimate interfaces, and an outer boundary crossed only by
declared authority.

The system uses four recurring forms:

1. **Frames** identify managed environments and other owned boundaries.
2. **Ports** are deliberate openings in a frame. Every crossing meets one.
3. **Routes** show live access or shared state. A route never drifts across a
   boundary without a port.
4. **Stops** terminate undeclared, unsupported, or unverified paths before work
   is admitted.

The result should feel like a piece of first-party systems engineering:
precise, sparse, legible, and visually confident. The diagrams are part of the
identity rather than generic illustrations placed beside it.

## Mark

The mark is an `S` constructed as a continuous route through a four-corner
boundary. The dark field is the managed environment; the warm corner brackets
establish its boundary; the acid route is the one explicitly admitted
connection.

The route intentionally continues beyond both sides of the field. Spacesuit is
not an air gap: it controls connections. At small sizes the silhouette remains
a compact S and four registration corners; at larger sizes the boundary/route
idea becomes visible.

Do not add a helmet, visor, orbit, star, shield, lock, cloud, cube, or circuit
board to the mark. Do not place the mark inside another container.

## Graphic grammar

- Use an orthographic grid, open space, and a small number of decisive forms.
- Use square terminals, 45-degree chamfers, and four-corner registration marks.
- Use warm white for structure, not pure white.
- Use color only to identify routes, ports, and hard stops.
- Keep all primary routes horizontal or vertical. Chamfers belong to frames,
  not to connections.
- Use one visual hierarchy: 8–12 px structural strokes, 3–4 px live routes,
  2 px component outlines, and 1 px construction detail at a 1440 px canvas.
- Prefer diagrams that explain the actual control model over metaphorical art.
- Do not use gradients, shadows, glows, glass, depth effects, simulated
  screens, stock iconography, or decorative sci-fi detail.

## Palette

| Token | Value | Use |
| --- | --- | --- |
| Field | `#0B0E0F` | Primary canvas and mark field |
| Warm white | `#F4F1E8` | Boundaries, structure, primary type |
| Panel | `#111617` | Interior modules |
| Construction | `#252B2C` | Grids and quiet rules |
| Muted | `#89908E` | Secondary labels |
| Live | `#C7FF4A` | Primary admitted route and verified workspace state |
| Interface | `#53D6FF` | Secondary interface or network route |
| Worker | `#FFB84A` | Headless/attached-shell route |
| Stop | `#FF6B4A` | Denial and fail-closed termination |

Color has semantic meaning. Do not recolor accents for variety.

## Typography

Graphics use a system monospace stack:

`ui-monospace, SFMono-Regular, Consolas, monospace`

Labels are uppercase, short, and widely tracked. Explanatory prose belongs in
the document, not inside the image. No font files are embedded, so the SVGs
remain portable and license-neutral.

## Asset roles

- `spacesuit-mark.svg` — primary icon and favicon-ready source.
- `spacesuit-hero.svg` — the complete visual thesis: independent local
  interfaces, one managed development world, and explicit external authority.
- `spacesuit-shared-work.svg` — three interfaces operating on one live
  workspace, process space, and set of services.
- `spacesuit-architecture.svg` — the admission path from owner declaration
  through compile, realize, and verify, including fail-closed exits.

All four assets must read as one family. A new diagram should be assembled from
the same frames, ports, routes, stops, palette, stroke hierarchy, and label
style before any new motif is introduced.

## Research principles

The Oxide identity is useful as a process precedent because its visual system
grows from computing's own notation, uses diagrams as brand material, and
maintains discipline across mark, interface, pattern, and technical
communication. Spacesuit applies those principles to its own vocabulary of
managed environments and controlled authority. It does not copy Oxide's mark,
glyphs, diagrams, layouts, or exact palette.

Primary research:

- [Pentagram — Oxide](https://www.pentagram.com/work/oxide/story)
- [Oxide Computer Company](https://oxide.computer/)

## Review standard

Every asset is reviewed at its intended README width and the mark at 16, 24,
32, 48, 64, and 96 px on both light and dark fields. Review checks silhouette,
spacing, hierarchy, label collisions, contrast, SVG validity, accessible
title/description, and semantic consistency.
