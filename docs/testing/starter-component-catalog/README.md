# Editable starter component catalog

The R244 native workspace showed a single small Field notes board between
Chat and Local Comments. The supplied Pen view at 40% instead has two long
lanes of examples. One stacks a pager, table parts and rows, cards and
surfaces. The other stacks varied fields, choice controls and dialogs. The
new starter uses that division and density, with original inventory content,
an independent palette and authored OpenPencil layers. It contains no reference
pixels, imported kit or proprietary source.

## What is in the asset

- `starter-components` is the first and only explicit page, named **Components**.
  Its authored infinite-canvas background is `#F2F2F2`. The catalog frame is
  transparent and does not substitute for the page background.
- The original `starter-overview` board is still the first root at (0, 0).
  All 35 old authored nodes, original variables and document metadata are
  unchanged. R244 node pins can still resolve by the old IDs. Old page-less
  point anchors also remain on page one at the same coordinates. Local
  Comments storage, read-only policy and Save As authority are unchanged.
- The new catalog adds 175 authored nodes with 22 reusable Frame masters,
  19 canonical Ref instances and three real variant groups. Component names
  carry the searchable prefixes Tables, Cards, Surfaces, Forms, Dialogs and
  Actions. The Layers tree has separate Data & surfaces and Fields & dialogs
  columns. No new kit or library registration is needed.
- The six-row inventory table has reusable row and pager origins. Five rows
  are linked instances with independent label, owner, date and status
  overrides. Cards and dialogs have nested action refs. Surface Treatment,
  Alert Tone and Button Style use the existing variant descriptor and
  paired text descendants. These are editable design specimens, not a
  running form or simulated pagination interaction.

## Camera handoff

At **1280 × 1130** with settled default-width Chat and Local Comments, the
professional usable band is x=386–992 and y=52–1130. The professional stage
origin is (0, 0). At **40%**, use `pan_x=440`, `pan_y=-248` to put
`starter-catalog` at logical screen (440, 72). This clears the tool rail
and fits both columns before the Comments dock. For other aperture sizes,
anchor catalog world (0, 800) at (usable left + 54, usable top + 20) if
there is room. Narrow windows can pan horizontally at the same zoom.
Do not fit the full page to height to frame this intentionally tall canvas.
The initial camera remains host-owned.

Coordinates are **absolute document x, y, width, height**. Screen origins
under the recommended camera are logical px.

| Specimen / layer ID | Document bounds | Screen origin |
| --- | --- | --- |
| Catalog `starter-catalog` | 0, 800, 1280, 3140 | 440, 72 |
| Data lane `cat-data` | 44, 1044, 660, 2570 | 457.6, 169.6 |
| Fields lane `cat-forms` | 748, 1044, 488, 2810 | 739.2, 169.6 |
| Pager master `cat-pagination` | 264, 1203, 440, 46 | 545.6, 233.2 |
| Table scaffold `cat-table-scaffold` | 44, 1335, 660, 150 | 457.6, 286 |
| Inventory table `cat-table` | 44, 1594, 660, 459 | 457.6, 389.6 |
| Row master `cat-record-row` | 44, 1693, 660, 48 | 457.6, 429.2 |
| Route map instance `cat-record-map` | 44, 1741, 660, 48 | 457.6, 448.4 |
| Card master `cat-card` | 44, 2177, 318, 230 | 457.6, 622.8 |
| Surface variants `cat-surface-set` | 44, 2548, 660, 342 | 457.6, 771.2 |
| Text field `cat-field` | 748, 1203, 488, 129 | 739.2, 233.2 |
| Verification code `cat-code` | 748, 1670, 488, 106 | 739.2, 420 |
| Choice controls `cat-choice` | 748, 2026, 488, 202 | 739.2, 562.4 |
| Alert variants `cat-alert-set` | 748, 2334, 488, 492 | 739.2, 685.6 |
| Form modal `cat-modal` | 748, 3178, 488, 273 | 739.2, 1023.2 |
| Button instance `cat-action-demo` | 44, 3494, 194, 55 | 457.6, 1149.6 |
| Modal instance `cat-modal-example` | 748, 3488, 488, 273 | 739.2, 1147.2 |

Keep the zoom and horizontal pan and move `pan_y` to **-420** to see the
bottom specimens. Return toward `pan_y=72` for the original Field notes at
world (0, 0), or select it in Layers.

## Verify masters, instances and an editable copy

1. Open **File → Open bundled library** and frame the catalog using the
   camera above. It should leave Chat and Local Comments independent.
   Both lanes should be visible at 40% without changing the user’s profile,
   left tab or installed UI kit.
2. Use **File → Save As** to a disposable `.op`. In the copy, open the
   sidebar’s **Components** tab and search `records table` or `text field`
   under the document components. Drag an origin onto the canvas. The new
   authored node should be a `ref`, not another reusable master. The separate
   Libraries / UI-kit picker is not the source for these origins.
3. Compare `cat-record-row` and `cat-record-map` in Layers or the saved source.
   The former is a reusable Frame with editable descendants. The latter
   targets it by ID and keeps Route map / Review as overrides. The master
   remains Dock survey / Ready. Select **Sample / Add record** lower on the
   canvas and switch its Style to Outline. The Ref retargets to
   `cat-action-outline` and moves “Add record” onto its paired label.
4. Save and reopen the copy. Verify that the variant and label persist,
   page color remains `#F2F2F2`, and no profile-local review threads are in
   the copy. Returning to the bundled source should still show its original
   component and review sidecar.

No-build checks are `python3 tools/generate-starter-catalog.py --check` and
`python3 tools/test_starter_catalog.py -v`. The fixture verifies the legacy data
checksum, unique IDs, local Ref targets and override keys, live variant links,
and the 40% aperture. The existing desktop bundled-library test now also
switches a variant in the actual Save As copy and reloads it. The new native
schema/project test checks the component registry and ref-resolved text.
Neither Rust test nor a native product window was run in the child. No Cargo,
preview, viewport default, installed source or user files were modified.
