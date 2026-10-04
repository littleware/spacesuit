# Logo provenance

The Spacesuit logo in this directory was constructed from scratch as exact vector geometry in code: straight lines and true circular arcs, exact parallel offsets for strokes and exact boolean unions, written out as cubic Béziers. The wordmark was outlined from Big Shoulders Bold (SIL Open Font License 1.1). No pre-existing product asset, template, stock illustration, generated image, traced geometry, or third-party artwork is included, and no image generator was used at any stage, including ideation.

| Asset | Purpose | Method | Fonts | License | Accessibility |
| --- | --- | --- | --- | --- | --- |
| `svg/` | Canonical masters: symbol, small-size symbol, wordmark, horizontal and stacked lockups, each in five colourways | Constructed geometry; outlined wordmark | Big Shoulders Bold as outlines; no font dependency | Apache-2.0 with the repository | Title `Spacesuit`; the shape carries the meaning in one colour |
| `pdf/`, `print/` | Vector PDF (RGB), CMYK PDF and EPS (FOGRA39), Pantone spot-colour PDF | Written from the same geometry; CMYK by ICC conversion | None | Apache-2.0 with the repository | Same artwork as the masters |
| `png/` | Transparent exports, 16–2048 px | Rendered from the SVG masters | None | Apache-2.0 with the repository | Same artwork as the masters |
| `app-icon/`, `favicon/` | macOS, Windows and Slack app icons; website favicons | Rendered from the same geometry; 16–32 px sizes use the small-size symbol | None | Apache-2.0 with the repository | Reviewed at actual pixel sizes; contrast of every key part at least 3:1 |
| `social/` | Repository social preview, Open Graph card, avatar | Rendered; the cards' headline text is set in Big Shoulders Bold and Inter | Rendered text only | Apache-2.0 with the repository | Mark kept inside the avatar's circular safe area |
| `terminal/` | CLI banner | Block-character text art generated in code from a rendering of the small-size symbol | None | Apache-2.0 with the repository | Plain-text and ANSI versions |
| `guidelines/spacesuit-logo-guidelines.pdf` | Illustrated usage guidelines | Rendered document | Embedded subsets of open-licensed fonts | Apache-2.0 with the repository | Text document |

The SVG masters are the editable source of record. The construction code that generated them is kept with the delivered logo package outside this repository, and reproduces these files byte for byte.

| Canonical source | SHA-256 |
| --- | --- |
| `svg/spacesuit-lockup-horizontal-color-reversed.svg` | `54f9778ae4d8d0035db3003e289e02104da37f0f7ac4d99c66964774328e6843` |
| `svg/spacesuit-lockup-horizontal-color.svg` | `3af57c2a0ff9d3b6223aeb34c91cc5228ddd51122560f33178a0cf5cf81ea78e` |
| `svg/spacesuit-lockup-horizontal-grayscale.svg` | `873037756d1eb4936e7b3fc715620c01cc2186122b12422e42cb6d20262aa5ee` |
| `svg/spacesuit-lockup-horizontal-mono-dark.svg` | `27c3968e7b036a844a688bf0da0d744e95b5d3b688edaaa97ba72a8ccb154e00` |
| `svg/spacesuit-lockup-horizontal-mono-light.svg` | `d7a203522c0b4e1186c8ade9cbce4a98cfcce3c2722df46401e5552566139717` |
| `svg/spacesuit-lockup-stacked-color-reversed.svg` | `63c034223df2ab6a432e27dd30f48bac5172912f32255691726f86a3e2a9fa96` |
| `svg/spacesuit-lockup-stacked-color.svg` | `912be88788033d4c9d93c49e5a5652b103610843316f3cace05ddfc5312811ec` |
| `svg/spacesuit-lockup-stacked-grayscale.svg` | `68e478fa38d8e2c0f6f56bdbaaa77baf450a85098ffd5b7065dfc09bf54ef526` |
| `svg/spacesuit-lockup-stacked-mono-dark.svg` | `565b1a2f3ac2072d7cf983d40cccb85c1cf08a08139c76e47dbccdfed94e3a20` |
| `svg/spacesuit-lockup-stacked-mono-light.svg` | `5f471f9c3ff35973467fc8cf6e5e6041578a9abc31108517aa13384e54d86d5c` |
| `svg/spacesuit-symbol-color-reversed.svg` | `61a4e50fdadb11d4eee9b9c23b1ffd9899b69a678fc8c4ece84df30d8c12df48` |
| `svg/spacesuit-symbol-color.svg` | `57b0b3b234f9109fcf8a62c83646a13cc135b24e27bd407f185d457b22d311b7` |
| `svg/spacesuit-symbol-grayscale.svg` | `27045d029af58c71d447a7b21d8f112d3355a2e3bb879bd8fa1410e46753039d` |
| `svg/spacesuit-symbol-mono-dark.svg` | `fe4f8c11dbb470416bfd2cb580682f61ec992071061e2179cc613763e10e1900` |
| `svg/spacesuit-symbol-mono-light.svg` | `cb4437d65d2752dd60c247e01743ef0b8aaffd0efa864a18d4d2a0773db8692c` |
| `svg/spacesuit-symbol-small-color-reversed.svg` | `72bedb39afdfcaa59f0659bfb345d51d3ed5263a9c0eb6cf9de4223edef65f40` |
| `svg/spacesuit-symbol-small-color.svg` | `12b6f06259d405d7ca4901710b2a816c09cbc4bf7b0def29a4036629a61cce4d` |
| `svg/spacesuit-symbol-small-grayscale.svg` | `16bd52e5d5a8bd943ae1133204c71cb54d8b538b6e8eb7bcca0be21d7138e973` |
| `svg/spacesuit-symbol-small-mono-dark.svg` | `a2ea9b6b914e6e4551d66b85f1d55306082318d1be839091c7e92e1c1c544371` |
| `svg/spacesuit-symbol-small-mono-light.svg` | `4ee9be69636cb68678ee335bc8f181a8b2dd6d0d0825ab8d696eb175f07f2006` |
| `svg/spacesuit-wordmark-color-reversed.svg` | `10bcfe58132ef444de3991f19b7189914d6d0682c9486217a3b745dd0be06ef6` |
| `svg/spacesuit-wordmark-color.svg` | `7a7ff08adcd1b30da4e549240874c18a1ba8a3c8a4b9a9f63fe5f93842562f8e` |
| `svg/spacesuit-wordmark-grayscale.svg` | `cae9192ec6768cad4e15a7b8a079d28393ced374fd150c86e7fa2534b761ed17` |
| `svg/spacesuit-wordmark-mono-dark.svg` | `7a7ff08adcd1b30da4e549240874c18a1ba8a3c8a4b9a9f63fe5f93842562f8e` |
| `svg/spacesuit-wordmark-mono-light.svg` | `2266fa74a4a7a5a04f70b38d4fbf27cba6425e322d5282f8f5105ae50c4dfe22` |

The masters contain no line breaks, so a checkout that converts line endings does not change their hashes.

## Verification properties

- The SVG masters contain only flat-filled paths: no text, raster payload, external resource, script, style, font link, gradient, filter or shadow. The one exception elsewhere is `favicon/favicon-adaptive.svg`, whose small style block switches its colours with the browser theme.
- Every SVG master has the title `Spacesuit`.
- The symbol is reviewed at 16, 24, 32 and 48 px; the small-size symbol is used from 16 to 24 px.
- The contrast of every key part against `#FFFFFF` and `#0D1117` and colour-vision simulations (protanopia, deuteranopia, tritanopia, achromatopsia) are in the guidelines.
- The symbol reads as the same shape in one colour, so no part of its meaning depends on colour alone.
