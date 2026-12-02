# R83 · Shared left navigation

The integrated release passed both CanvasKit replays, including gap clicks, real Pages actions and the Present/Esc round trip. [Release measurements and captures](../r82-r84-release/README.md)

The biggest common difference is where the Layers tree begins. Pen uses the same tab strip and title band for Layers and Slides. OpenPencil put its Pages controls in front of Layers and moved the tab targets when Slides opened. R83 gives both destinations a stable header and keeps OpenPencil’s working Pages controls in a bounded footer within Layers. The separate Sidebar button on the canvas tool rail stays where it was.

## Measurements

All coordinates are CSS pixels. Both lanes use dark appearance at DPR 2, desktop pointer input and browser scale 1. The fresh public Pen tab started anonymous and went offline before edits. The Pen art is two handmade frames and a nested rectangle created using only visible controls. The product loads a disposable copy of the two-page [R12 synthetic art](../fixtures/editor-layer-tree.op); the artwork is not part of the color or geometry comparison.

| Same measurement at 1298 × 1029 and 820 × 900 | Pen observed | Release baseline observed | R83 verification gate |
| --- | --- | --- | --- |
| Layers and Slides targets while in Layers | `(255,64,29,29)` and `(285,64,29,29)` | `(258,64,28,28)` and `(286,64,28,28)` | Exact match |
| Same targets while in Slides | Unchanged | `(256,64,29,29)` and `(285,64,29,29)` | Exact match, no movement |
| Title and its divider | Band `(8,95,378,48)`, divider y142 | Layers section beneath Pages, Slides band already at y95 | Shared band and divider y142 |
| First semantic Layers row | `(9,149,376,28)` | `(14,234,366,24)` with two real pages | Exact match, 85 px higher than baseline |
| Selected layer chip, separate from its hit band | x15–379, `#283751` | x14–380, `#2b3b55` | Exact match |
| Hovered unselected layer chip | x15–379, `#313133` | x14–380, `#333335` | Exact match, keeps selected layer intact |
| Dark panel and title divider | `#27272a`, `#333338` | `#262628`, baseline Slides divider `#39393d` | Exact match |
| Active / inactive hovered tab fills | `#3d3d3f` in both cases, different pressed state | Layers active `#272727`, Slides hover `#333335`, Slides active `#3b3b3d` | Exact match, real hover never activates the tab |
| Inactive Slides focus, sampled 2 px above target | `#3d3c42`, 3 px outside the target | No paint at this point, blue ring centered on the edge | Outside ring within one RGB level; same pressed state and selected document node |
| First slide hit target and Present height | `(20,155,354,160)`, 32 px | Identical | Unchanged |
| External Sidebar | x12 closed, x398 open | Identical | Same x values and identical sampled canvas artwork bounds and pixels through closing and reopening |

On the one-page R60 deck, the same release’s first Layers row was y202. The difference was already 53 px before adding another page. Header controls are not stand-ins for document contents. Pen’s right-side Design Inspector follows the selected node and is not a left navigation destination. We saw no Pages section in the anonymous Layers panel. OpenPencil still switches, adds, renames and deletes actual pages from its footer, with separate scrolling from Layers. Adding and undoing a page are exercised through the real UI in the replay.

[Pen wide Layers](evidence/pen-wide-layers.png) · [Baseline wide Layers](evidence/baseline-wide-layers.png) · [Pen narrow Layers](evidence/pen-narrow-layers.png) · [Baseline narrow Layers](evidence/baseline-narrow-layers.png) · [Pen narrow Slides](evidence/pen-narrow-slides.png) · [Baseline narrow Slides](evidence/baseline-narrow-slides.png)

[Pen first empty view](evidence/pen-wide-empty.png) · [Pen inactive keyboard focus](evidence/pen-wide-tab-focus.png) · [Baseline inactive keyboard focus](evidence/baseline-wide-tab-focus.png) · [Pen row hover](evidence/pen-wide-row-hover.png) · [Baseline row hover](evidence/baseline-wide-row-hover.png) · [Pen receipts](evidence/pen.json.gz) · [Product baseline receipts](evidence/baseline.json.gz)

## Reproduce

From the repository root, use a locally installed Chrome and Node 22.2 or later. The commands use the supplied existing web bundle and daemon read-only and do not run Cargo, install anything, or copy wasm. The baseline bundle is the R79–81 release in `b8bf35238`’s [verification receipt](../r79-r80-release/evidence/verification.json), SHA-256 `55cc8bc09cb4973a4289b028de028df66a3519241b904f8a885c94703089b4ae`.

```sh
proof=$(mktemp -d)
r83=docs/testing/r83-left-navigation
export OPENPENCIL_REPLAY_DAEMON=/absolute/path/to/integration/target/release/op-host-web-server
node "$r83/replay.mjs" pen "$proof/pen"
node "$r83/replay.mjs" baseline "$proof/baseline" /path/to/read-only/release/web-package
node "$r83/replay.mjs" verify "$proof/candidate" /path/to/integration/target/web-package
```

The reference and baseline modes both passed at both widths on Chrome `158.0.8127.37`. Both reached the inactive Slides tab through trusted Tab without changing the selected layer. Pen accepted Enter in the narrow run. In the retained wide run Enter did not open Slides, so the replay used a normal click and records the distinction. OpenPencil’s baseline accepted Enter at both widths, with the nested Mint layer and its Inspector intact. Mint's visible canvas bounds were unchanged across the Sidebar close/reopen at each width.

The candidate checks use physical DPR-2 composited pixels, real mouse and Tab/Enter, the live CanvasKit mirror and local document receipts. They test that clicking the measured gap and the unimplemented trailing slots does not alter selection, enter Slides by keyboard, run its real Present action, exit with Escape, switch Pages, add a page with `+`, and undo that edit. The existing Inspector and the canvas pose must survive the Sidebar and tab switches and the Present round trip. Slide-card paint, row fitting, keyboard selection and hover-exit are additionally covered by the established [R77 gates](../r77-slide-card-visual/README.md), and the existing [R80 tool and camera replay](../r80-canvas-tool-rail/README.md) still applies.

The child worktree did not build Rust or claim a candidate browser run. The `verify` mode and the new `workbench_navigation_` and `workspace_tab_motion_tracks_hover_without_encoding_selection` Rust tests are the integration owner’s after-change gates. Existing tiny touch, Inspector, canvas-tool and slide-thumbnail code paths were not redesigned.

## Deliberate gaps

- Chat remains the real OpenPencil Agent destination. Chat history, Components and Libraries are not represented by empty or disabled lookalikes. The reference’s boardless Slides button is still a gap. OpenPencil only shows Slides where it has actual boards to list.
- Touch density, light-theme pixel matching, Rubik and exact glyphs, and keyboard focus after a pointer press are not full parity. OpenPencil preserves existing Layer hover actions and exposes keyboard focus through its semantic mirror. The matched inactive tab wash, visible focus indicator and active document selection remain independent.
- Pages is a product-only footer, not a claimed Pen control. This preserves existing OpenPencil functions without taking over the common title and rows. No new page, component, or chat features are introduced.
