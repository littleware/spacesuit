# Spacesuit visual brief

This is the single brand reference for Spacesuit: the logo, its colors and
type, which file to use for which job, and the language of the diagrams. Every
brand file lives in this directory. How each file was made is recorded in
[`PROVENANCE.md`](PROVENANCE.md).

## Communication goal

Show a serious, self-contained development system that gives Codex the tools
needed for real work while making every connection beyond that system explicit.
The owner is Mission Control: local and remote paths converge on one governed
environment, and Radio is the communication medium that keeps that relationship
intact away from the desk. The visual should feel capable and calm, not
punitive, toy-like, militarized, or falsely invulnerable.

## Metaphor

**Clipped in.** The one piece of gear that lets you work somewhere hard, and
its gate only opens on your say.

The logo is a carabiner, the tether, whose gate is drawn as a gleam of light,
so on dark backgrounds the same loop also reads as a helmet.

- **Equipped.** A carabiner is the most basic, most trusted piece of equipment
  for working where you otherwise could not. Climbers, riggers, and
  spacewalkers are all clipped in. Equip your agents.
- **Control.** The gate is the deliberate opening: one strong closed loop with
  exactly one way through, which opens only when you open it. Set the rules.
- **Contact.** A carabiner exists to keep you attached. Spacewalkers stay
  tethered to the station; your agent stays clipped to you over Radio.
- **Continuity.** The tether moves with you. Wherever you pick up, you are
  still connected to the same work.

Larger diagrams extend that language with authenticated connections and visible
gates for host, network, engine, and external-target resources. The suit is a
life-support work system rather than an astronaut mascot or security shield.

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

## Logo

The symbol is one carabiner set at -30 degrees. Its body is a closed loop with
a single gap, and the gate that fills the gap is a flat gleam shape. The
wordmark is SPACESUIT in capitals. The symbol reads as the same shape in one
color, so no part of its meaning depends on color.

| Layout | Use |
| --- | --- |
| `symbol` | Carabiner with the gleam gate. `color` and `grayscale` put it on the Graphite visor tag; the other colorways are the bare mark. |
| `symbol-small` | Small cut for 16 to 24 px: heavier body, blunter gleam, wider gaps. |
| `wordmark` | SPACESUIT in Big Shoulders Bold capitals, outlined. |
| `lockup-horizontal` | Primary logo for a README or site header. |
| `lockup-stacked` | Square and tall spaces. |

Each layout comes in five colorways: `color` (light backgrounds),
`color-reversed` (dark backgrounds), `mono-dark` (one color on light),
`mono-light` (one color, reversed, on dark), and `grayscale`.

File names follow `spacesuit-<layout>-<colorway>[-<size>].<ext>`. Favicons keep
their standard web names so they can be dropped into a site unchanged.

### Which file for which job

| Job | Use |
| --- | --- |
| Website, docs, README | `logo/svg/spacesuit-lockup-horizontal-color.svg` on light, `logo/svg/spacesuit-lockup-horizontal-color-reversed.svg` on dark |
| Slides, office documents, video | `logo/png/` at twice the display size (1024 or 2048) |
| Offset print | the `-cmyk.pdf` or `-cmyk.eps` file in `logo/print/` |
| Screen printing, T-shirts, stickers | the `-color-spot.pdf` file in `logo/print/` (Pantone separations) |
| Embroidery, engraving | `logo/svg/spacesuit-symbol-mono-dark.svg`, given to the embroidery digitizer |
| macOS app and disk image | `logo/app-icon/macos/` (`.icns`, `.iconset`, 1024 px master) |
| Windows installer and taskbar | `logo/app-icon/windows/spacesuit-app-icon-windows.ico` |
| Radio Slack app | `logo/app-icon/slack/` (512 or 1024 px) |
| Browser tab | `logo/favicon/` |
| Profile avatars | `logo/social/spacesuit-avatar-400x400.png` (safe inside a circular crop) |
| Repository social preview, Open Graph | `logo/social/` |
| Command-line banner | `logo/terminal/` |
| README badges | `badges/` |

### Folders

| Folder | Contents |
| --- | --- |
| `logo/svg/` | Masters and the editable source of record. Clean SVG paths, no raster images, no external references, text outlined. RGB. |
| `logo/pdf/` | Vector PDF of every SVG master (RGB). |
| `logo/print/` | CMYK PDF and EPS (FOGRA39) of every SVG master, plus spot-color PDFs with Pantone separations. |
| `logo/png/` | Transparent PNGs. Symbols at 16, 32, 48, 64, 128, 256, 512, 1024, and 2048 px; lockups and wordmarks from 64 to 2048 px wide. |
| `logo/app-icon/` | macOS (1024 px master on the macOS grid, `.icns`, `.iconset`, SVG, PDF), Windows (`.ico` with 16, 24, 32, 48, and 256 px, plus PNGs), and Slack (512 and 1024 px, SVG). |
| `logo/favicon/` | `favicon.svg`, `favicon-adaptive.svg` (follows the browser's light or dark theme), `favicon.ico` (16, 32, 48), PNGs, `apple-touch-icon.png`, and 192 and 512 px icons. |
| `logo/social/` | Repository social preview 1280 by 640, Open Graph 1200 by 630, and avatar 400 by 400 (PNG and SVG) with a circular-crop safe area. |
| `logo/terminal/` | `banner.txt` (plain text) and `banner.ansi` (with color codes) for command-line banners. |
| `logo/guidelines/` | The illustrated logo guidelines (PDF, 15 pages). |
| `logo/mockups/` | The logo in use (PNG): README header on light and dark, browser tab, dock and taskbar, chat app icon, social card, stickers, title slide, and T-shirt. For reference; make production artwork from the files above. |

`favicon.svg` is the mark on its Graphite tag, which reads on light and dark
tabs alike. For the bare mark that follows the browser's theme instead, link
`favicon-adaptive.svg`. For the repository social preview, upload
`logo/social/spacesuit-github-social-preview-1280x640.png` in the repository
settings, and point `og:image` at
`logo/social/spacesuit-open-graph-1200x630.png`.

### Clear space and minimum sizes

X is the height of the letter S in the wordmark (in a lockup) or one quarter of
the symbol height (symbol alone). Keep X clear on all sides.

| Element | Minimum on screen | Minimum in print |
| --- | --- | --- |
| Symbol | 16 px (small cut up to 24 px) | 5 mm |
| Horizontal lockup | 120 px wide | 28 mm wide |
| Stacked lockup | 64 px wide | 16 mm wide |
| Wordmark | 72 px wide | 18 mm wide |

### Small sizes

Use the small cut from 16 to 24 px and the master from 32 px up. In browser
tabs and on Windows the mark sits on the Graphite visor tag.

- The body grows from 4u to 5.2u. The gleam's top grows with it, its widest
  point from 4.8u to 5.76u, and its tail from r 0.45u to r 0.9u, so the tail
  never drops below one pixel at 16 px.
- The gaps at the ends of the gate grow from 1.25u to 2.1u, so the opening
  survives anti-aliasing.
- The loop is slightly wider (17u by 12u) to keep the inside open.
- Favicons and the 16 to 32 px Windows and macOS icon slots are built from the
  small cut.

### Rules

- Use the Graphite visor tag on light backgrounds and the bare mark (yellow
  shell, white gleam) on dark backgrounds.
- Never set the yellow mark, yellow text, or yellow line art on white
  (1.56:1).
- Keep the -30 degree angle; align by the bounding box.
- Never close the gate, join it to the body, or add details inside the loop: no
  visor outline, prompt, second highlight, or radio waves.
- The gleam is always a flat shape: white on dark, the body's color in
  one-color work. No stretching, recoloring outside the palette, outlines,
  gradients, glows, or shadows.

## Color

The palette is named High-vis.

| Color | HEX | RGB | CMYK (FOGRA39) | Nearest Pantone | On `#FFFFFF` | On `#0D1117` | Use |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Tether Yellow | `#FFC72C` | 255 199 44 | 4 24 88 0 | 123 C (delta E 0.0) | 1.56:1 | 12.13:1 | The shell. Mark color on dark grounds and on the visor tag; the field for social cards, stickers, and slides. |
| Graphite | `#1F2022` | 31 32 34 | 80 70 58 81 | Neutral Black C (delta E 1.1) | 16.30:1 | 1.16:1 | The visor: the tag and the app icon. Mark and wordmark on light grounds. |
| Glint White | `#FFFFFF` | 255 255 255 | 0 0 0 0 | none: unprinted paper, or opaque white ink on dark stock | 1.00:1 | 18.92:1 | The gleam, and only the gleam: on dark grounds and on the visor tag. |
| Chalk | `#F4F1EA` | 244 241 234 | 5 5 9 0 | 9224 C (delta E 3.8) | 1.13:1 | 16.78:1 | Wordmark on dark grounds; light surfaces. |

Proportion: Tether Yellow 40%, Graphite 40%, Chalk 15%, Glint White 5%. Yellow
is the shell and the field for big moments. Graphite is the visor: the tag, the
app icon, and text on light. Glint White is only ever the gleam. Chalk is text
on dark. Never use yellow text or yellow line art on white.

The diagrams keep their own deep-space palette, described under
[Diagrams](#diagrams), and share Tether Yellow with the logo.

CMYK values are ICC conversions from sRGB to FOGRA39 (ISO Coated v2), relative
colorimetric with black-point compensation. Pantone references are the nearest
Solid Coated match by CIEDE2000 against published sRGB equivalents. Confirm
both against a physical Pantone guide and a press proof before printing.

Contrast is WCAG 2 relative-luminance contrast. Graphics need at least 3:1.
Shapes, labels, and line styles carry meaning in addition to color.

## Typography

- **Wordmark:** Big Shoulders Bold (Patric King and The Big Shoulders Project
  Authors), SIL Open Font License 1.1. Set in capitals, tracked +46/1000 em,
  and outlined.
- **Supporting type:** Inter Regular, Medium, and SemiBold (SIL Open Font
  License 1.1) for text and interface work; Big Shoulders Bold for short
  display lines in capitals.
- **Documentation and diagrams:** the reader's system sans-serif and monospace
  stacks, so a diagram lays out the same on every machine.

The logo files contain outlines only, so no font is needed to use them. No
asset links to a font, and only the guidelines PDF embeds font subsets.

## Badges

The README header carries three badges in `badges/`: the license, the CLI's
implementation language, and the supported platforms. They state facts, never
maturity or status. Each is a flat SVG, 18 px tall with 3 px corners, with a
label on the left and a value on the right in white 11 px text from the
system sans-serif stack, with fixed text widths. One style block switches the
colors with the browser theme.

| Part | Light | Dark |
| --- | --- | --- |
| Label | `#555555` | `#3D444D` |
| License value | `#0E75B6` | `#0E75B6` |
| CLI value | `#B7410E` | `#B7410E` |
| Platform value | `#1F883D` | `#238636` |

White text has a contrast of at least 4.5:1 on every part. A new badge states
a fact that the documentation records, links to that page or file, and is
declared in the public content manifest like any other asset.

## Tone

Precise, optimistic, and workmanlike: a real tool developers already trust with
their weight, with no AI magic. Avoid fear-based security imagery, padlocks as
the sole metaphor, exaggerated armor, or claims of invulnerability.

## Diagrams

This section is the diagram design system: the themes, tokens, elements, and
rules for drawing and changing the documentation diagrams. The diagrams use a
deep-space palette that sits beside the logo: near-neutral navy fields, one
connection color, and Tether Yellow for ready lights and open gates.

### Themes

A theme sets only the connection color. Each theme has three values: a bright
shade for dark fields, a deep shade for light fields, and a pale tint for
focused areas on light fields. Every other token is shared by all themes.

| Theme | Bright, on dark fields | Deep, on light fields | Tint | Character |
| --- | --- | --- | --- | --- |
| **Periwinkle (current default)** | `#A1B8FF` | `#586ABD` | `#EFF3FF` | Twilight blue-violet, close to the complement of Tether Yellow. Calm and spacious. |
| Nebula violet | `#B794FC` | `#805DC0` | `#F5F1FF` | The violet of nebula photographs. The most space-like theme and the strongest contrast with the yellow gates. |
| Signal blue | `#7DC2FF` | `#2F74BB` | `#EBF5FF` | Same family as the navy fields. Technical, closer to sky or instrument panels than to space. |
| Oxygen cyan | `#4CD7E8` | `#0098A7` | `#EAF9FC` | The original diagram color. Bright on dark, teal on light. |
| Mint | `#64D6AF` | `#008764` | `#E9F8F1` | Fresh on dark, but beside yellow gates and coral warnings it reads as a traffic light. Avoid it in diagrams that show gates. |

All six diagrams use the same theme. To change it, replace the current theme's
three values with the new theme's three values in every diagram, then record
the new digests (see [Making or changing a diagram](#making-or-changing-a-diagram)).
Nothing else changes, because marker IDs and class names do not name a color.

### Shared tokens

| Token | HEX | Use |
| --- | --- | --- |
| Deep space | `#0C111A` | Dark field and its cards; primary text on light fields; the outline around yellow on light fields |
| Panel | `#1A2331` | Trusted host, environment, and terminal surfaces |
| Raised panel | `#151D29` | Grouping panels on the dark field |
| Tether Yellow | `#FFC72C` | Ready lights, open port gates, and accent lines |
| Warning coral | `#F26456` | Risk and review on dark fields: review gates and warning text |
| Deep coral | `#C64034` | Warning text on light fields |
| Cloud | `#F5F6F6` | Light field; primary text on dark fields |
| White | `#FFFFFF` | Cards and provider boundaries on light fields |
| Slate | `#98A3B3` | Card outlines, plain links, and secondary text on dark fields |
| Deep slate outline | `#7C8796` | Card and boundary outlines on light fields |
| Deep slate | `#475261` | Secondary text and plain flow lines on light fields; rules on dark fields |
| Rule | `#DBE0E6` | Dividers on light fields |

### Fields

Every diagram starts with one opaque field: a rounded rectangle that fills the
canvas, with a corner radius of 28 to 30. The field keeps the diagram the same
on light and dark pages.

- **Dark field**, for the Mission Control overviews (`spacesuit-hero*.svg`):
  Deep space. Text is Cloud, secondary text is Slate, connections use the
  bright shade, cards are Deep space with a Slate outline, and grouping panels
  are Raised panel.
- **Light field**, for the architecture and Radio diagrams: Cloud. Text is Deep
  space, secondary text is Deep slate, connections use the deep shade, cards are
  White with a Deep slate outline, and focused cards and the environment panel
  use the tint with a deep-shade outline.
- **Dark islands** on a light field (the trusted host and the project
  configuration) are Panel. Inside an island, follow the dark-field rules: the
  cards there are Deep space with a bright-shade outline.

### Elements

Sizes are given for wide diagrams, then narrow ones.

| Element | Treatment |
| --- | --- |
| Connection | Theme line, 4 or 5 px, round caps and joins, with the `arrow-connection` marker; a two-way connection has the marker at both ends |
| Policy step across lanes | Theme line, 3 px, dashed `7 6`, with the `arrow-connection` marker |
| Plain flow | Deep slate line on light fields and Slate on dark fields, 4 or 5 px, with the `arrow-flow` marker where it has a direction |
| Open port gate | A rounded rectangle across the line, 28 by 34 to 36 with radius 8 to 9, or 36 by 40 to 42 with radius 10. On dark fields: Deep space fill and a Tether Yellow outline of 4 or 5 px. On light fields: Tether Yellow fill and a Deep space outline of 2.5 or 3 px |
| Review gate | The open port gate with a Warning coral outline, on dark fields |
| Ready light | Tether Yellow circle, radius 7, or 8 to 9; on light fields it adds a 2 px Deep space outline |
| Yellow line on a light field | A Tether Yellow line over a Deep space line 3 px wider, with the `arrow-accent` marker: a yellow arrowhead outlined in Deep space |
| Provider boundary | White panel with a dashed Deep slate outline, `7 6` to `9 8` |
| Planned element | A card with no fill and a dashed outline, `7 6` to `8 7`, in the theme's deep shade on light fields and its bright shade on dark fields. It has a `PLANNED` caption in the same color, a primary-color title, secondary-color detail, no ready light, and no connection. Use it only for owner-approved future support that the current contract does not include |
| Optional element | A current element that works only after the owner enables it, such as Radio and its Hub. It keeps its normal card, ready light, and connections, and adds an `OPTIONAL` caption in the field's secondary color: on the card's caption line when there is room, otherwise directly above the card or in its group caption, such as `OPTIONAL · ANY HARNESS`. Never draw it dashed, because dashes mean planned work, provider boundaries, and policy steps |
| Harness group | A panel with no fill and a 2 to 3 px solid outline, Deep slate outline on light fields and Slate on dark fields, with an `AGENT HARNESS` caption. It holds the current harness card and the planned harness cards; a line from a client that works with any harness lands on the group, not on one card |
| Warning label | Warning coral text on dark fields, Deep coral text on light fields |
| Container icon | An outlined square with a short lid line above it, in the connection color |

Markers use `viewBox="0 0 12 12"` with the path `M1 1l10 5-10 5z`, sized 8 on
wide diagrams and 5 to 6 on narrow ones.

### Type and spacing

| Role | Wide | Narrow | Weight and tracking |
| --- | --- | --- | --- |
| Lane label, capitals | 14 to 15 px | 20 to 22 px | 700, 2.2 to 2.5 px |
| Heading | 19 to 24 px | 28 px | 700 |
| Label | 16 to 18 px | 22 to 24 px | 650 |
| Secondary text | 14 to 15 px | 20 to 22 px | 400 |
| Caption, capitals | 12 to 13 px | 20 to 22 px | 700, 1.1 to 1.6 px |

Text uses the `system-ui, sans-serif` stack, and commands and configuration use
the `ui-monospace` stack. Wide diagrams are 1200 to 1280 px and narrow ones
640 px, set by `viewBox` alone. Keep a margin of 38 to 40 px from the field
edge, round cards to 14 to 17 and panels to 20 to 34, and keep labels clear of
lines and card edges.

### Contrast

Contrast is WCAG 2. The targets are 3:1 for lines, outlines, and gates and
4.5:1 for text.

- Dark field: Cloud 17.46:1, Slate 7.40:1, Tether Yellow 12.12:1, Warning coral
  6.06:1. Periwinkle bright is 9.74:1; the other bright shades are 7.79:1 to
  10.98:1.
- Light field: Deep space 17.46:1, Deep slate 7.33:1, Deep slate outline
  3.37:1, Deep coral 4.64:1 (5.02:1 on White). Periwinkle deep is 4.61:1; the
  other deep shades are 3.21:1 to 4.57:1.
- Tether Yellow is 1.44:1 on Cloud, so on light fields it appears only inside a
  Deep space outline or casing.

### Making or changing a diagram

1. Start from the closest existing diagram, and keep a wide and a narrow
   companion for each subject.
2. Choose the field from its role: an overview uses the dark field, a mechanism
   uses the light field.
3. Use only the shared tokens and the current theme. Do not add colors,
   gradients, filters, shadows, glows, or opacity effects.
4. Give the SVG a `title` and `desc` that explain the relationships, use system
   font stacks, and embed no external resource, raster image, font, or script.
   Use plain punctuation with no em dashes.
5. Show meaning with shape, line style, and labels as well as color: arrowheads
   for direction, gates for openings, dashes for policy steps, provider
   boundaries, and planned elements, and an `OPTIONAL` caption for optional
   elements.
6. Render at native width and check that no label touches a line or card edge.
7. Record the SHA-256 of each changed file in `PROVENANCE.md` and in the public
   content manifest, then recompute `contentRevision` with the algorithm in
   `IFC-PLATFORM-PUBLIC-CONTENT-001`.

The mark never appears inside explanatory diagrams; their shared palette,
connection geometry, and boundary shapes carry the identity instead.

### Diagram files

- `spacesuit-hero-vertical.svg`: narrow documentation overview of Mission Control:
  the Codex direct clients and their CLI, Desktop, and Codex Remote paths,
  optional Slack-first Radio and its Hub as the one client for any harness,
  planned Claude and Pi direct clients, and the equipped Spacesuit environment
  with its agent harness group.
- `spacesuit-architecture-vertical.svg`: narrow architecture and control
  diagram for native interfaces grouped by harness (a phone on Codex Remote,
  Codex Desktop, and the Codex CLI for Codex; planned Claude Code, Claude
  Desktop, and Pi clients; optional Slack Radio and its Hub for any harness;
  and VS Code), the OpenAI relay and Slack cloud provider boundaries, the agent
  harness group, environment-side work, policy compilation, runtime
  enforcement, external-target adapters, and explicit access.
- `spacesuit-radio-vertical.svg`: narrow Radio explanation: when the owner
  enables Radio, ordinary Slack clients reach the optional installation-scoped
  Radio Hub on the trusted host over outbound Slack connections, and the Hub
  drives the official app-server inside the selected environment through that
  environment's private authenticated session. A Planned providers lane below
  the Slack path shows Discord, Matrix, Telegram, and Teams. The Radio path
  never uses backend exec/attach, and the session carries only app-server
  frames and bounded attachment operations, not a general listener or
  forwarding path; the optional Codex CLI path (`codex --remote`)
  uses an authenticated controller-owned backend raw tunnel to expose the
  WebSocket only on host loopback, with no container port publication or
  general forwarding path, and continues the same app-server thread.
- `spacesuit-hero.svg`, `spacesuit-architecture.svg`, and
  `spacesuit-radio.svg`: wide companions for focused documentation and site
  layouts that can support their horizontal detail.

Architecture diagrams show one persistent primary environment container. A
departed setup-instance marker shows that namespace-scoped kernel
policy was installed and proved before workload admission. Policy DNS and the
pass-through gateway belong to the native host controller, with hostname routes
through the gateway and direct arrows only for explicit IP or CIDR grants.
Slack is a provider projection, not canonical storage. Codex Desktop uses
key-authenticated SSH that terminates in the primary environment and the
official app-server proxy, or Codex Remote. Codex Remote is the app-server's
remote control through OpenAI's relay: a paired phone and Desktop in remote
mode connect to the relay, and the environment dials out to it through the
host egress allowlist, so nothing listens for them on the host. Draw the relay
as a provider boundary and the environment's outbound line in Tether Yellow.
The Codex CLI uses the authenticated host-loopback tunnel. Every client,
including Slack, attaches
without a required prior disconnect and continues the same canonical thread;
simultaneous presence is not guaranteed.

Each environment runs one agent harness, and each harness has its own set of
direct clients: today the official Codex app-server, with the phone, Codex
Desktop, and the Codex CLI. Planned harness cards mark a Claude harness built
on the Claude Agent SDK, whose direct clients are Claude Code and Claude
Desktop, and a Pi harness with its own Pi clients; both stay outside the first
version. Claude Code and Claude Desktop are clients, not harnesses, so they
appear only on the client side. Slack Radio is the only client that works with
any harness, because Spacesuit does not maintain harness-specific clients that
would have to follow every harness release. Group the client side by harness,
with each planned harness card naming its direct clients, and label the Slack
client and its landing point as any harness.

Radio is optional, and its installation-scoped Hub runs on the trusted host
only for owners who enable it. Every diagram that shows Radio marks the Slack
client and the Radio Hub as optional elements, names the Hub, and labels the
Hub's line into the environment as the private session.

Radio reaches the owner through a chat provider. Slack is the current provider
and the only one the Mission Control and architecture diagrams show. Discord,
Matrix, Telegram, and Teams are planned and appear only in the Radio diagrams,
in their own Planned providers lane below the Slack path: one planned card per
provider, never inside or attached to the Slack provider boundary, because each
has its own app, credentials, connection, and privacy. Each card names the
provider's own connection and its disclosure: Discord, Telegram, and Teams can
read bot conversations, and Matrix supports end-to-end encrypted rooms. Keep
Slack-only claims, such as no inbound listener, in the Slack lane, since a
Teams bot needs a public HTTPS endpoint.

The system stays diagrammatic, friendly, and technically precise across README,
documentation, terminal, and release surfaces.

## Motion

Video intro: the gate swings open, the carabiner clips onto the wordmark, and
the gate snaps shut and catches the light.

## Rendering and accessibility

- The symbol is reviewed at 16, 24, 32, and 48 px. The small cut is used from
  16 to 24 px.
- Every SVG master carries the title `Spacesuit`.
- The contrast of every key part of an app icon or favicon is at least 3:1.
- Primary diagram text uses strong light/dark contrast and no external font.
  The vertical documentation compositions keep essential labels readable at
  narrow sizes; the SVG description and adjacent Markdown alt text carry the
  complete meaning.
- SVG titles and descriptions explain relationships that are not obvious from
  the adjacent prose.
- Markdown alt text describes meaning rather than repeating filenames.
- No external image, stylesheet, font, script, or raster payload is embedded.
  The one style block is in `logo/favicon/favicon-adaptive.svg`, where it
  switches the mark's colors with the browser theme.

## Trademark and license

- A formal trademark clearance search is still required before registration,
  in every market where Spacesuit will be used.
- The logo uses no elements, colors, or lettering associated with other brands
  or with any space agency, and implies no affiliation or endorsement.
- These files are licensed with the repository under Apache-2.0. Apache-2.0
  grants no permission to use the Spacesuit name or logo as trademarks beyond
  describing the origin of the work (section 6).
- Big Shoulders and Inter are licensed under the SIL Open Font License 1.1. The
  logo files are outlined artwork and contain no font software.
