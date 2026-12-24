# spacesuit.dev

The source of spacesuit.dev: the home page, the `docs/` handbook rendered
unchanged, and the Install, Security and News pages. It is built with
VitePress on the deploying computer and served by Cloudflare as a Worker with
static assets. No CI job builds or deploys it.

## Layout

| Path | What it is |
| --- | --- |
| `pages/` | The site's own pages. `index.md` renders the home page component. |
| `.vitepress/config.mts` | Site settings, navigation, and the docs sidebar, which follows the sections of `docs/README.md`. |
| `.vitepress/theme/` | The brand theme: fonts, colors, the nav logo, the home page, the footer, the figure carousel and the larger view of screenshots and diagrams. |
| `.vitepress/theme/media.json` | Every video and screenshot the home page shows. |
| `media/diagrams/` | The two wide hosting diagrams in light and dark. On phones, `.vitepress/theme/components/NarrowDiagram.vue` lays out the same steps vertically. |
| `media/` | The launch videos, captions and screenshots. They show other products' screens, so they are not tracked here; see [Launch media](#launch-media). |
| `scripts/stage.mjs` | Copies `pages/`, `docs/` and `media/` into `.src/`, the folder VitePress builds from, converts `.srt` captions to WebVTT, and records the length of each media file for `worker.js`. |
| `scripts/check-dist.mjs` | Refuses to deploy a build that misses a media file or has a file over Cloudflare's 25 MiB limit. |
| `worker.js` | Answers requests for part of a file under `/media/`, which static assets always serve whole. A video needs them to start part way through, and Safari needs them to play at all. Every other path is served without it. |
| `wrangler.jsonc` | The Worker and its two public domains, `spacesuit.dev` and `www.spacesuit.dev`. `spacesuit.dev` also serves Previews, such as `stage.spacesuit.dev`. |

Links in `docs/` that point outside the handbook, such as the README or the
example configuration, open on GitHub. Links to a folder's `README.md` open its
index page.

## Work on the site

```console
cd site
npm ci
npm run dev
```

`npm run dev` stages the source and serves the site at `http://localhost:5173`.
Run it again after editing `docs/`; the theme and `pages/` reload by themselves.

## Deploy

Who: the project owner. From where: the owner's own computer, logged in with
`npx wrangler login` to the Cloudflare account that holds `spacesuit.dev`.

```console
cd site
npm ci
npm run deploy:staging
```

`npm run deploy:staging` builds the site, checks the build, and deploys it as
the Preview named `stage`, at `https://stage.spacesuit.dev`, without touching
the live site. Cloudflare Access, set on the Worker for previews only,
asks for the owner's sign-in there.

```console
npm run deploy
```

`npm run deploy` builds the site, checks the build, and publishes it to
`spacesuit.dev` and `www.spacesuit.dev` with the pinned Wrangler. A bad deploy
is undone with `npx wrangler rollback`.

## Launch media

The videos and screenshots are kept in the private `littleware/spacesuit-media`
repository. Copy them in before deploying. With both repositories checked out
side by side, from this repository's root:

```console
cp -r ../spacesuit-media/site/media/. site/media/
```

The site builds without them, and both deploy commands refuse a build that
misses one of them. Each file must stay under 25 MiB.
