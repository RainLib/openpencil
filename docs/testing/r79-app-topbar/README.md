# R79 · Application bar document group

The integrated release passed all four browser comparisons. For a candidate with the independently checked R83 navigation, add `--with-r83-navigation` to the pixel check. The original comparison is unchanged by default. [Release captures and receipts](../r79-r80-release/README.md)

The largest compatible mismatch in the anonymous comparison was Projects. Pen’s dashboard target begins at **97.17 CSS px**. OpenPencil’s began at **58 px**, with the Import launcher stranded between Projects and the document title. R79 moves Projects to **97 px** and groups the two real file commands before it. It also gives the filename and the real edit indicator a shared baseline, then adjusts the separator and Projects hover to the measured neutral tones. No changes to shared workspace layout, camera, the right app cluster or the frame scheduler are needed.

## Observed and proposed mapping

Pairs are lossless crops of separate actual Chrome frames, with the anonymous Pen editor on the left and the managed OpenPencil baseline on the right. Both have a viewport DPR of 2. Pen used a new anonymous `untitled.pen` in a fresh browser profile. The browser went offline before any actions, and its own Settings control selected each theme. OpenPencil ran the existing loopback daemon against a disposable `untitled.op`, with an explicit private managed config and no signed-in session. The canvas backings do not need to match the capture DPR for the CSS measurements, and the product can cap its backing scale at the wider size.

| 820 × 900 | 1298 × 1029 |
| --- | --- |
| [Dark](evidence/baseline-narrow-dark.png) · [Light](evidence/baseline-narrow-light.png) | [Dark](evidence/baseline-wide-dark.png) · [Light](evidence/baseline-wide-light.png) |

The earlier R77 `pen-c-away.png` and `c-away.png` pair shows the same row in a Slides editor, not the blank-document default. This pass captured a new blank comparison at that same narrow size as well as wide. See the parent `docs/pen-dev-page-rebuild.md` for the broader editor audit and [raw R79 DOM rectangles and RGB samples](evidence/measurements.json) for the four new comparisons.

All values below are CSS pixels in the standalone web editor. Native keeps its existing traffic-light reservation and applies the same offsets after it. The values do not depend on the viewport width except where indicated by `W`.

| Element | Live anonymous Pen | Existing OpenPencil | R79 source and expected candidate |
| --- | --- | --- | --- |
| Entry group | Branding/menu `(13,10,82.17,32)` | File `(12,12,42,28)`, then Projects, then Import `(90,12,42,28)` | File `(13,12,40,28)`, Import `(55,12,40,28)`. Two distinct commands in the 82 px footprint. |
| Dashboard / Projects | `(97.17,12,28,28)` | `(58,12,28,28)`, node `43100` | `(97,12,28,28)`, same node and action. |
| Document separator and label | Hairline at x=133, y=18–34. `untitled.pen` DOM starts at x=142.17, 13 px Rubik medium. | Hairline x=136, y=19–33. Rust filename origin x=140, 13 px `system-ui`. | Hairline `(133,18,1,16)`. Filename remains 13 px in the product family, with origin x=142 and measured neutral ink. |
| File status | Adjacent `Auto-saved` and `Not synced`, specific to Pen’s local/hosted path. | Only the real localized edit marker when dirty, 11 px on a separate baseline. | Existing dirty marker at 12 px, 3 px after measured filename width, on its baseline. No indicator for a clean document, and no sync claim. The long-name extension, Git reservation and clipping still use the title slot. |
| Primary right buttons | Goodies `W−112`, Settings `W−80`, Play `W−48`, each 28 × 28 centered at y=26. | Goodies, theme, Play already use those positions. | Unchanged. Theme remains a theme toggle, not a copy of Pen’s Settings. Other product utilities keep their existing order and actions. |

Pen’s idle Projects ink is RGB `(200,200,200)` dark and `(2,2,2)` light. At `x=102, y=26`, the hover wash settles to `(42,42,44)` dark and `(234,234,234)` light. The baseline wash at the equivalent point in its Projects target was `(38,38,40)` dark and `(229,229,229)` light. [Dark hover pair](evidence/projects-hover-dark.png) · [Light hover pair](evidence/projects-hover-light.png).

R79 uses the measured 6 px Projects radius and the measured wash relative to the OpenPencil surface. Light has a different rest surface (`243` versus Pen’s `246`), so the candidate wash is expected near `231` rather than `234`. Holding the pointer down on Pen retained the settled wash. OpenPencil keeps its existing stronger held-press cue and its Dashboard press ownership, which can show the overlay scrim before release. The candidate does not add transitions or a new focus appearance. Pen’s File keyboard outline was observed in both narrow themes and in wide dark. The traversal did not reach a focus-visible Pen Dashboard target. OpenPencil’s File keyboard activation and Escape focus return were observed on the baseline. The candidate checks the existing File and Dashboard focus/activation at the new bounds. No control in the changed row acquires a disabled state. [Narrow dark File focus comparison](evidence/file-focus.png).

The anonymous Sign In and Download controls describe Pen’s distribution and hosted session. They are not matched with nonfunctional UI. OpenPencil keeps its genuine account capability gate, Agents & MCP, Collaborate, locale, fullscreen, export, Goodies, theme and Preview/Play. The File menu still owns opening, Save and Save As. Import still opens the existing Figma/HTML chooser from its new anchor. Dashboard retains Projects and File → Drafting table retains the existing Studio route. Signed-in Pen and OS-level window buttons are not exercised by this browser comparison.

## Candidate replay for the build owner

From the integrated checkout with the already-built canonical bundle and daemon, run the direct production-page test. The script does not build, stage, copy or instrument Wasm. It launches loopback managed daemons on OS-assigned ports, each with a private config and its own scratch document and Chrome profile. Requires Node with WebSocket, Chrome (`R11_CHROME` overrides its path), Python and Pillow.

```sh
r79="$PWD/docs/testing/r79-app-topbar"
r79_out="$(mktemp -d "${TMPDIR:-/tmp}/op-r79.XXXXXX")"
node "$r79/replay.mjs" "$PWD/target/web-package" "$PWD/target/release/op-host-web-server" \
  "$PWD/crates/op-host-web/assets/canvaskit" "$r79_out"
python3 "$r79/pixels.py" check "$r79_out"
```

Positive checks use trusted pointer and Tab/Enter. File opens with Open/Save/Save As rows and Escape restores its trigger. Import opens a real canvas popup at the new x without invoking File or Projects. Projects opens its real dialog through both pointer and keyboard. A drawable scratch selection exposes the Inspector and the dirty label without saving over the fixture. The product checks retain the 52 px chrome header and the existing sidebar, layer rail, toolbar, canvas and zoom bounds around those actions. The title, divider and two gutters must not open surfaces or alter selection or Sidebar visibility. The right row and the sidebar’s resting shoulder must match the baseline pixels for the same Chrome/viewport/daemon mode. The pixel command emits candidate comparisons in `r79_out`, ordered Pen, baseline, candidate, and reports the measured Projects wash.

Use the build owner’s single Cargo target for Rust verification. The shared tests cover exact paint/hit positions, negative gutters, hover and press paint in both themes, truthful dirty-state paint, title bounds and the unaffected right anchors. The existing embed, host Home, menu and tooltip fixtures cover their own gates and commands.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib top_bar
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib top_bar_home_tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib import_menu_routes_its_two_rows_to_figma_and_html
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --test r63_top_bar_tooltip
```

Keep the real-frame checks separate from the direct production page. Reuse the coordinator’s instrumented [R63](../r63-topbar-tooltip/README.md) candidate site and disposable east Deck, and its [R15](../r15-play-frame-owner/README.md) replay stage. Run the tests below against those stages. The R63 normal runs must show a trusted cold hover, a visible tooltip after dwell, no short-visit or outside-target tooltip, no duplicate submits per real rAF, and editor keyboard/focus on return from Play. R15 is the independent check that entry, motion and return still submit at most once per rAF. Empty-editor Preview in the R79 browser replay is not a substitute for either Deck gate.

```sh
r63="$PWD/docs/testing/r63-topbar-tooltip"
node "$r63/product-replay.mjs" "$R63_ORIGIN" "$R63_SCRATCH_DECK" "$r79_out/r63-narrow-light" narrow light --fixed --mode=normal
node "$r63/product-replay.mjs" "$R63_ORIGIN" "$R63_SCRATCH_DECK" "$r79_out/r63-wide-dark" wide dark --fixed --mode=normal
node "$PWD/docs/testing/r15-play-frame-owner/replay.mjs" "$R15_ORIGIN" "$r79_out/r15-play" --play-only
```

## Evidence boundary

Recorded here are the actual public reference, the existing web baseline and source-only checks. The baseline worktree was `c4dfecfae`. The served Wasm SHA-256 was `c20a2ec6ff516ea1ba942dc9c3d3e5642f176a4c7cfb206132bb0c822838b32b` and the daemon SHA-256 was `d06018c55a355992e70211d702ba6b07d05d907c246d3670a6fc826fab2e9efe`. Chrome was `158.0.8127.37`. The pairs regenerated from the raw captures, and the candidate pixel gate rejected the real narrow-dark baseline at the identity divider. Targeted `rustfmt --check`, `node --check`, widget boundary and diff whitespace checks passed. The worker did not run a Rust build, Native or candidate browser replay. The commands above are authored candidate gates, not candidate receipts.
