# Spacesuit visual brief

## Communication goal

Make Spacesuit feel like a serious piece of developer infrastructure with a
point of view: the working environment is complete and capable; every crossing
beyond it is deliberate.

The art should be recognizable before it is explained. It must hold the energy
of the branch's first visual direction without inheriting its miniature
terminal windows, dashboard boxes, glow effects, or diagram clutter.

## Governing concept

The system is built from three inseparable forms:

1. **The visor:** an abstract, forward-weighted protective volume. It suggests
   an engineered working interior without drawing an astronaut or a literal
   piece of equipment.
2. **The tether:** one continuous cyan line that begins at a native interface
   and becomes useful state inside the volume.
3. **The port:** a compact lime aperture that turns a crossing into a deliberate
   act. Denied paths visibly end at the shell.

This keeps the strongest ideas from the original Spacesuit artwork—dark field,
bright working line, protected volume, and controlled connection—then compresses
them into a distinctive editorial system.

## Graphic language

- Flat vector construction, large-scale forms, and decisive negative space.
- Deep navy fields with frost-white shells and an electric cyan working plane.
- One metaphor per asset; secondary detail supports the metaphor rather than
  becoming a simulated user interface.
- Direct labels and paths instead of floating cards, windows, or containers
  within containers.
- Square line endings, compact ports, and hard stop bars make crossings precise.
- No gradients, glows, shadows, glass, texture, stars, rockets, astronaut
  figures, stock icons, or decorative sci-fi.
- No isometric rooms, dashboard grids, or generic SaaS illustration patterns.

## Mark construction

The primary mark is a ported visor rather than a helmet illustration:

- a forward-weighted navy shell;
- a wide frost rim that stays legible at favicon size;
- a cyan tether entering from the left;
- one lime port at the boundary; and
- a cyan endpoint held entirely inside the working volume.

The asymmetry prevents the mark from becoming a generic shield or app-icon
monogram. Its silhouette and light rim carry recognition even when accent
colors are unavailable.

## Palette

| Token | Value | Purpose |
| --- | --- | --- |
| Deep field | `#081426` | Primary background and maximum contrast |
| Shell ink | `#101D33` / `#13223A` | Mark and interior structure |
| Frost | `#F3F6F3` | Shell, primary type, and negative space |
| Working cyan | `#35D3E1` | Tether, workspace, and active path |
| Port lime | `#C7F36B` | Declared aperture or admitted crossing |
| Stop coral | `#F06F69` | Physical stop on a denied path |
| Slate | `#8291A9` | Secondary structure and quiet paths |

Color does not carry state by itself. A passing line crosses a physical
aperture; a denied line meets a visible stop.

## Typography

Use the reader's system sans-serif for explanatory labels and the system
monospace stack for paths, files, and runtime facts. Type is subordinate to the
geometry, never baked into the mark, and never dependent on an external font.

## Asset family

- `spacesuit-mark.svg`: the compact ported-visor signature.
- `spacesuit-hero.svg`: a wordless macro composition in which a native prompt
  sends one working tether through the shell.
- `spacesuit-shared-work.svg`: three interfaces cross separate ports and
  converge on one live workspace.
- `spacesuit-architecture.svg`: one authority line crosses compile, realize,
  and verify apertures; failed paths terminate at the exact gate that rejects
  them.

## Rendering and accessibility

- Review the mark at 16, 24, 32, 64, and 128 px on light and dark fields.
- Keep diagram labels readable when the README column narrows to 640 px.
- Provide SVG titles and descriptions plus meaningful Markdown alt text.
- Embed no external image, stylesheet, font, script, or raster payload.
- Preserve all canonical art as compact, editable SVG geometry.
