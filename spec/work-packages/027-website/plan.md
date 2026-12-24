---
type: feature-plan
feature_id: '027'
title: Spacesuit website
status: draft
owners: ['@emyhrer']
created: '2026-12-23'
updated: '2026-12-24'
spec_ref: spec/work-packages/027-website/spec.md
requirements_impacted: [NFR-PLATFORM-OPS-003]
interfaces_touched: [IFC-PLATFORM-PUBLIC-CONTENT-001]
risk_level: low
rollout_strategy: vertical
---

# Implementation plan: Spacesuit website

## Design

1. VitePress builds the site. It reads Markdown folders as they are, keeps the
   handbook's relative links, and includes search and dark mode.
2. `scripts/stage.mjs` copies `site/pages/`, `docs/` and `site/media/` into an
   untracked folder that VitePress builds from. Nothing under `docs/` changes to
   suit the site.
3. Cloudflare serves the built files. `worker.js` runs only for `/media/` and
   answers requests for part of a file, which video playback needs.
4. `scripts/check-dist.mjs` runs before both deploy commands and refuses a build
   with a missing media file or a file over Cloudflare's size limit.

## Architecture delta

The site adds no process, store, interface or dependency to Spacesuit. Its
JavaScript builds and serves the website and is not part of any Spacesuit
executable, image, package or bundle, so the native Rust rule in
`NFR-PLATFORM-OPS-004` is unaffected. `worker.js` is the one part that runs on
Cloudflare: its static assets are always served whole, and Safari plays a video
only when it can ask for part of the file.

## Verification

- `npm ci`, `npm run build` and `node scripts/check-dist.mjs` in `site/`, once
  with the launch media and once without.
- A link, anchor and image check of the built site. Check that a missing
  diagram or an oversized asset blocks deployment.
- Use the local Worker to check whole files, byte ranges, seeking and
  captions without deploying.
- A layout, accessibility, cookie and request check of every page, covering light
  and dark, and desktop and phone width.
- Check phone diagrams and wide code examples with a keyboard. Verify
  sidebar links and disclosure controls separately.
- `python -B tests/test_public_content.py` for page and asset records and
  the separate claims for hosting and Kubernetes target access.
