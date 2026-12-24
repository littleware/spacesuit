---
type: feature-tasks
feature_id: '027'
title: Spacesuit website
status: draft
owners: ['@emyhrer']
created: '2026-12-23'
updated: '2026-12-24'
plan_ref: spec/work-packages/027-website/plan.md
---

# Tasks: Spacesuit website

1. [x] Add the site source, with its guide, under `site/`.
2. [x] Accept `site/` paths and website pages in the public content contract, and
   record the site's pages and diagrams.
3. [x] Build from a clean checkout with and without the launch media, and check
   links, layout, cookies and requests to other hosts.
4. [x] Align the site, handbook and public content contract with the launch
   decision in #187. Hosting on an existing Linux ARM64 or AMD64 cluster
   follows WP-026 and G12. Granting an agent access to a Kubernetes target
   follows WP-012. Website checks do not qualify a release.
5. [x] Keep the Open source mark clear of its text at every breakpoint. Give
   the examples and diagrams keyboard focus, separate handbook links from
   disclosure controls and meet 4.5:1 text contrast in both themes.
6. [x] Provide vertical Docker and Kubernetes diagrams on phones, including
   the home page, expanded cluster diagram and launch post.

## Local verification on 2026-12-24

- A clean dependency install and both builds passed. The pre-deploy check
  refused a build without the 19 launch files, each missing diagram and a
  file above the size limit. The complete build passed.
- All 49 HTML pages resolved their internal links, anchors and images.
  At 320, 390 and 1440 pixels in light and dark mode the browser checks
  found no layout overflow, cookie changes, third-party requests or
  automated accessibility violations. The home page also passed a sweep
  of 21 widths per theme from 320 to 1920 pixels.
- Keyboard checks covered example scrolling, diagram selection, closing
  the expanded diagram, and operating handbook links and section controls.
  The local Worker served all six videos, including byte ranges and seeks.
