# Spacesuit visual brief

## Communication goal

Show a serious, self-contained development system that gives Codex the tools
needed for real work while making every connection beyond that system explicit.
The owner is Mission Control: local and remote paths converge on one governed
environment, and Radio is the communication medium that keeps that relationship
intact away from the desk. The visual should feel capable and calm, not
punitive, toy-like, militarized, or falsely invulnerable.

## Metaphor

The core form is a compact suit helmet and collar: a capable working volume
with a bright visor and one controlled tether. Larger diagrams extend that
language with authenticated connections and visible gates for host, network,
engine, and external-target resources. The suit is a life-support work system
rather than an astronaut mascot or security shield.

## Graphic language

- Flat vector geometry, rounded technical panels, one strong boundary, and
  generous internal space.
- Tethers and port gates show explicit connection and direction.
- Small status lights distinguish verified path, governed connection, warning,
  and denied state without relying on color alone.
- Diagrams use labels and simple geometry; decorative assets avoid tiny
  baked-in explanatory text.
- Diagrams use crisp fields and strokes without gradients, glow, filters,
  shadow effects, decorative stars, or generic AI imagery.

## Mark construction

The primary mark uses five large shapes: helmet silhouette, light rim, dark
visor, cyan visor reflection, and lime collar signal. One secondary cyan tether
meets a compact lime half-port on the lower-left shell contour. The port is a
deliberate three-sided form with no hidden fourth edge: its body sits beneath
the shell while its open outline follows the local tangent and overlaps beneath
the contour for a seamless edge. The tether enters along the corresponding
normal rather than forcing an axis-aligned connector onto a curved surface. It
stays behind the helmet, never enters the face opening, and remains visually
subordinate to the five-shape core.

There are no additional sockets, decorative stars, orbit rings, circuitry, or
status-light clusters. The mark never appears inside explanatory diagrams;
their shared palette, connection geometry, and boundary shapes carry the
identity instead.

The silhouette must remain recognizable at 16 px and in a single color. Color
adds hierarchy but does not carry the helmet or collar meaning. The supplied
color SVG has a transparent background and is optimized for cloud or other
light surfaces. Place it on a cloud backing field when it appears on deep-space
or similarly dark surfaces so the complete outer silhouette remains visible.
The dark-theme placement asset repeats the canonical geometry without change
over one cloud rounded-square field; it is a presentation variant, not a second
mark.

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

- `spacesuit-mark.svg`: scalable helmet, collar, port, and controlled-tether
  mark.
- `spacesuit-mark-dark.svg`: the unchanged mark geometry on a cloud
  rounded-square backing for dark-theme placement.
- `spacesuit-hero-vertical.svg`: narrow documentation overview of Mission Control,
  the local official Codex path, Slack-first Radio, and the equipped Spacesuit
  environment.
- `spacesuit-architecture-vertical.svg`: narrow architecture and control
  diagram for native interfaces, environment-side work, policy compilation,
  runtime enforcement, external-target adapters, and explicit access.
- `spacesuit-radio-vertical.svg`: narrow Radio explanation: ordinary
  Slack clients reach a trusted host over outbound Slack connections, then a
  native Rust controller drives the official app-server inside the selected
  environment. The Radio-only path uses backend exec/attach and standard input
  and output with no listener; an optional official Codex Remote path uses an
  authenticated controller-owned backend raw tunnel to expose the WebSocket
  only on host loopback, with no container port publication or general
  forwarding path, and continues the same app-server thread.
- `spacesuit-hero.svg`, `spacesuit-architecture.svg`, and
  `spacesuit-radio.svg`: wide companions for focused documentation and site
  layouts that can support their horizontal detail.

Architecture diagrams show one persistent primary environment container and no
persistent controller, firewall, DNS, gateway, or engine mediation sidecar
container. A departed setup-helper marker shows that namespace-scoped kernel
policy was installed and proved before workload admission. Policy DNS and the
pass-through gateway belong to the native host controller, with hostname routes
through the gateway and direct arrows only for explicit IP or CIDR grants.
Slack is a provider projection, not canonical storage, and its handoff with
optional official Codex Remote is quiescent and continues the same thread.

The system stays diagrammatic, friendly, and technically precise across README,
documentation, terminal, and release surfaces.

## Rendering and accessibility

- Primary mark checks run at 16, 24, 32, 64, 128, the 360 px README placement,
  and 2000 px seam-inspection size on light backgrounds and with the required
  cloud backing field on dark backgrounds.
- Primary diagram text uses strong light/dark contrast and no external font.
  The vertical documentation compositions keep essential labels readable at
  narrow sizes; the SVG description and adjacent Markdown alt text carry the
  complete meaning.
- SVG titles and descriptions explain relationships that are not obvious from
  the adjacent prose.
- Markdown alt text describes meaning rather than repeating filenames.
- No external image, stylesheet, font, script, or raster payload is embedded.
