---
type: feature-spec
feature_id: '027'
title: Spacesuit website
status: draft
owners: ['@emyhrer']
created: '2026-12-23'
updated: '2026-12-24'
modules_touched: [platform]
interfaces_touched: [IFC-PLATFORM-PUBLIC-CONTENT-001]
requirements_impacted: [NFR-PLATFORM-OPS-003]
use_cases_impacted: []
requires_arb_review: false
security_sensitive: false
---

# Feature specification: Spacesuit website

## Outcome

`spacesuit.dev` introduces Spacesuit and publishes its handbook. The complete
site source is in `site/`, so the site can be built and checked from a checkout
of this repository alone.

## Behavior

- The site has five pages of its own: the home page, Install, Security, News and
  the launch post. Each has a page record in the public content manifest.
- Every other page is the handbook. The site publishes `docs/` as it is written,
  and its sidebar follows the sections of `docs/README.md`.
- The site's pages use the same claim records as the README and the handbook
  under `IFC-PLATFORM-PUBLIC-CONTENT-001`, INV-4. Work that has not shipped, such
  as other agents and chat services, is labelled as coming soon.
- The home page and the launch post show one diagram of Spacesuit on the owner's
  computer and one of Spacesuit on the owner's cluster, each in a light and a
  dark version in `site/media/diagrams/`. At phone width both diagrams
  use a vertical layout with readable labels and the same access boundaries.
- The website describes the owner's existing Kubernetes cluster as a hosting
  option on Linux ARM64 and AMD64. The hosting claim follows WP-026 and its
  independent G12 evidence. It grants no access to the cluster from within
  an environment.
- The launch videos and screenshots show other products' screens, so they are
  kept outside this repository and copied in before a deploy. The site builds
  without them, and a deploy that misses one is refused.
- The site sets no cookies and loads nothing from other hosts.
- The owner deploys from their own computer. Staging, at
  `stage.spacesuit.dev`, asks for the owner's sign-in and never changes the live
  site. Publishing is a separate command.

The [site guide](../../../site/README.md) has the layout, the commands and the
way back from a bad deploy.

## Explicit non-goals

- No Spacesuit runtime component, account, form, comment or database. Spacesuit
  never depends on the website.
- No copy of the handbook with its own edits.
- No hosted build or deploy job.

## Acceptance

- A clean checkout builds with `npm ci` and `npm run build`, with and without the
  launch media, and `scripts/check-dist.mjs` refuses the build without it.
- Every link, anchor and image inside the built site resolves.
- No page has covered or clipped text, sideways scrolling, a broken image, a
  cookie or a request to another host, in light and dark, at desktop and phone
  width. Keyboard users can scroll the examples, select diagrams and navigate
  handbook sections without nested controls.
- No accessibility finding is open.
- Every capability, platform and security statement on the site's pages has a
  claim record, and no page contradicts the README, the security model, the
  platform matrix or release evidence.
