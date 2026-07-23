# Spacesuit visual brief

## Communication goal

Show a serious, self-contained development system that gives coding agents the
tools needed for real work while making every connection beyond that system
explicit. The visual should feel capable and calm, not punitive, toy-like,
militarized, or falsely invulnerable.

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
adds hierarchy but does not carry the helmet or collar meaning. The SVG has a
transparent background so it can sit on cloud, deep-space, or ordinary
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

- `spacesuit-mark.svg`: scalable helmet-and-collar mark.
- `spacesuit-hero.svg`: cinematic overview of one complete project world,
  shared by a human and agent and entered through familiar cockpits.
- `spacesuit-cockpits.svg`: terminal, editor, in-editor, and headless doors
  into the same durable environment.
- `spacesuit-shared-work.svg`: a human and agent working against one live
  workspace, Git state, test loop, and service rail without a copy or sync
  boundary between them.
- `spacesuit-fleet.svg`: several independent project and pull-request
  environments observed from one flight deck, including a visibly contained
  service failure.
- `spacesuit-connections.svg`: a capable internal work system with narrow,
  capped, verified, and visibly broad connections beyond its boundary.
- `spacesuit-architecture.svg`: native editor and Codex interfaces, shared Dev
  Container, controller, plan, and explicit-adapter diagram for deeper
  technical documentation.

The system stays diagrammatic, friendly, and technically precise across README,
documentation, terminal, and release surfaces.

## Narrative sequence

The README illustrations are successive views of one idea rather than
independent decorations:

1. **Build a world, not a shell.** The hero introduces an entire project
   workstation inside one recognizable environment.
2. **Enter through any cockpit.** The same world remains in the center while
   terminal, editor, combined, and automated interfaces change around it.
3. **Share the live work.** Human and agent views meet at one workspace and one
   running system, with no handoff or synchronization step.
4. **Multiply worlds, not conflicts.** A fleet view gives each project,
   revision, or pull request its own mutable state and failure boundary.
5. **Open only deliberate connections.** A cutaway turns outside authority
   into physical ports whose caps, checks, and widths make their posture
   legible.

Dark scenes communicate possibility, activity, and scale. Light scenes explain
relationships and boundaries. A cyan mission path ties the sequence together;
lime marks ready or verified state, and coral marks a broad grant or contained
failure.

## Rendering and accessibility

- Primary mark checks run at 16, 24, 32, 64, and 128 px on light and dark
  backgrounds.
- Diagram text maintains strong light/dark contrast and uses no external font.
- SVG titles and descriptions explain relationships that are not obvious from
  the adjacent prose.
- Markdown alt text describes meaning rather than repeating filenames.
- No external image, stylesheet, font, script, or raster payload is embedded.
