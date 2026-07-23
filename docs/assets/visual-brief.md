# Spacesuit visual brief

## Communication goal

Show a serious, self-contained development system that gives Codex the tools
needed for real work while making every connection beyond that system explicit.
The visual should feel capable and calm, not punitive, toy-like, militarized, or
falsely invulnerable.

## Metaphor

The core form is a compact suit helmet and collar: a capable working volume, a
bright visor, and one authenticated tether entering through a visible side
port. Larger diagrams extend the same language with explicit adapters for host,
network, engine, and external-target resources. The suit is a life-support work
system rather than an astronaut mascot or security shield.

## Graphic language

- Rounded technical panels, one strong boundary, and generous internal space.
- Tethers and port gates show explicit connection and direction.
- Small status lights distinguish verified path, governed connection, warning,
  and denied state without relying on color alone.
- Diagrams use labels and simple geometry; decorative assets avoid tiny baked-
  in explanatory text.

## Mark construction

The primary mark uses five large shapes: helmet silhouette, light rim, dark
visor, cyan visor reflection/tether, and lime port/collar signals. The tether
enters from the native-host side through one unmistakable gate. There are no
decorative stars, orbit rings, miniature sockets, or status-light clusters.

The silhouette must remain recognizable at 16 px and in a single color. Color
adds hierarchy but does not carry the helmet, port, or tether meaning. The SVG
has a transparent background so it can sit on cloud, deep-space, or ordinary
interface surfaces.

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

- `spacesuit-mark.svg`: scalable helmet, collar, and controlled-tether mark.
- `spacesuit-hero.svg`: README overview of terminal, tether, equipped
  environment, and explicit connections.
- `spacesuit-architecture.svg`: host/controller, environment/runtime, and
  explicit-adapter architecture diagram.

The system stays diagrammatic, friendly, and technically precise across README,
documentation, terminal, and release surfaces.

## Rendering and accessibility

- Primary mark checks run at 16, 24, 32, 64, and 128 px on light and dark
  backgrounds.
- Diagram text maintains strong light/dark contrast and uses no external font.
- SVG titles and descriptions explain relationships that are not obvious from
  the adjacent prose.
- Markdown alt text describes meaning rather than repeating filenames.
- No external image, stylesheet, font, script, or raster payload is embedded.
