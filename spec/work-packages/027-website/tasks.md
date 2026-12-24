---
type: feature-tasks
feature_id: '027'
title: Spacesuit website
status: draft
owners: ['@emyhrer']
created: '2026-12-23'
updated: '2026-12-23'
plan_ref: spec/work-packages/027-website/plan.md
---

# Tasks: Spacesuit website

1. [x] Add the site source, with its guide, under `site/`.
2. [x] Accept `site/` paths and website pages in the public content contract, and
   record the site's pages and diagrams.
3. [x] Build from a clean checkout with and without the launch media, and check
   links, layout, cookies and requests to other hosts.
4. [ ] Bring the contract in line with the launch on Kubernetes hosting. Issue #187
   makes it part of the launch, and the home page, Install and the launch post
   present it as available. INV-7 of `IFC-PLATFORM-PUBLIC-CONTENT-001`,
   `HLR-PLATFORM-004`, `SCOPE-022` and `docs/project/product-scope.md` keep it out
   of the first version, and G12 has no accepted report. Install names only Linux
   amd64 clusters, while `docs/concepts/kubernetes.md` names ARM64 and AMD64.
5. [ ] Close the open layout and accessibility findings.
   - In windows between 900 and about 1400 pixels wide, the large mark in the home
     page's Open source section covers part of the text.
   - Wide code blocks on the home page and the diagram carousel take no keyboard
     focus at phone width.
   - Two text colors miss the 4.5:1 contrast: linked code in the light theme, at
     4.38:1, and comments in code blocks, at 3.28:1.
   - Each sidebar section in the handbook has one button inside another.
6. [ ] Add narrow versions of the two diagrams for phone screens.
