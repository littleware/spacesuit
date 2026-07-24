# Spacesuit visual brief

## Communication goal

Show a serious, self-contained development system that gives Codex the tools
needed for real work while making every connection beyond that system explicit.
The visual should feel capable and calm, not punitive, toy-like, militarized, or
falsely invulnerable.

## Metaphor

The core form is a compact suit helmet and collar: a capable working volume
with a bright visor. Larger diagrams add authenticated tethers and visible
ports for host, network, engine, and external-target resources. The suit is a
life-support work system rather than an astronaut mascot or security shield.

## Graphic language

- Rounded technical panels, one strong boundary, and generous internal space.
- Tethers and port gates show explicit connection and direction.
- Small status lights distinguish verified path, governed connection, warning,
  and denied state without relying on color alone.
- Diagrams use labels and simple geometry; decorative assets avoid tiny baked-
  in explanatory text.

## Mark construction

The primary mark uses five large shapes: helmet silhouette, light rim, dark
visor, cyan visor reflection, and lime collar signal. Connection tethers and
ports belong to the larger explanatory graphics, where their direction and
meaning can be labeled. There are no decorative stars, orbit rings, miniature
sockets, or status-light clusters.

The silhouette must remain recognizable at 16 px and in a single color. Color
adds hierarchy but does not carry the helmet or collar meaning. The supplied
color SVG has a transparent background and is optimized for cloud or other
light surfaces. Place it on a cloud backing field when it appears on deep-space
or similarly dark surfaces so the complete outer silhouette remains visible.

## Palette

| Token | Value | Purpose |
| --- | --- | --- |
| Deep space | `#09111F` | Primary dark field |
| Panel | `#14233A` | Environment and terminal surfaces |
| Oxygen cyan | `#4CD7E8` | Trusted connection and focus |
| Signal lime | `#B8F05A` | Verified or ready state |
| Warning coral | `#FF786B` | Explicit risk or denied transition |
| Cloud | `#F5F8FC` | Light text and light-context field |
| Slate | `#91A4BE` | Secondary text and inactive lines |

Shapes, labels, and line styles carry meaning in addition to color.

## Typography

Use the reader's system sans-serif and monospace stacks. No bundled font or
external font dependency is part of the identity. The wordmark is ordinary
text, not a custom glyph that impairs accessibility.

## Tone

Precise, optimistic, and workmanlike. Avoid fear-based security imagery,
padlocks as the sole metaphor, exaggerated armor, or claims of invulnerability.

## Asset family

- `spacesuit-mark.svg`: scalable helmet-and-collar mark.
- `spacesuit-hero.svg`: README overview of the native terminal, shared Dev
  Container, authenticated tether, and explicit connections.
- `spacesuit-architecture.svg`: native editor and Codex interfaces, shared Dev
  Container, controller, plan, and explicit-adapter architecture diagram.

The system stays diagrammatic, friendly, and technically precise across README,
documentation, terminal, and release surfaces.

## Rendering and accessibility

- Primary mark checks run at 16, 24, 32, 64, and 128 px on light backgrounds
  and with the required cloud backing field on dark backgrounds.
- Primary diagram text uses strong light/dark contrast and no external font.
  Small status copy is supplementary; the SVG description and README alt text
  carry the essential meaning at reduced display sizes.
- SVG titles and descriptions explain relationships that are not obvious from
  the adjacent prose.
- Markdown alt text describes meaning rather than repeating filenames.
- No external image, stylesheet, font, script, or raster payload is embedded.
