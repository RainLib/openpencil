# R118 · Floating Choose model groups

## What was visible

Chrome 158.0.8127.37, 2× DPR, fresh anonymous untitled Pen tabs, public static boot only.
The observed editor entry was `page-de931e5f62c3b46b.js`. The OpenPencil control
was the unmodified integrated parent `ae3a818c24283d2cc3be42c744a9a4f6528dc4c2`,
served from a read-only scratch copy with Wasm SHA-256
`8ec92e18270880040b4eaea0cf8319ec79018fa2ab28bbc3d36915aabc8f93ca`.

Both themes at each size included blank, a single selected rectangle, a draft
without a layer, and a draft with the rectangle selected. The Pen draft was
one line. The OpenPencil replay also exercises a two-line draft and the R110
pinned chip after clearing canvas selection. All dimensions below are settled CSS
pixels. The detailed coordinates include each state and both themes in
[receipts.json](receipts.json).

| Viewport | Pen main, blank / selected origin | Pen main and anchor | OpenPencil baseline | Pen blank side menus |
| --- | --- | --- | --- | --- |
| 820 × 900 | (450.5, 684) / (292, 684) | 240 × 170, 4 above the right-aligned 18 × 16 chevron | 240 × 120, same trigger anchor, no Image or SVG | Image and SVG left |
| 1298 × 1029 | (689.5, 813) / (575, 813) | 240 × 170, same chevron and gap | 240 × 120, same trigger anchor, no Image or SVG | Image and SVG right |

The Pen empty card has a 33 px search strip, a 36 px empty-results band, then
three 238 × 33 rows. Image and SVG have a left glyph and label, a right-aligned
current value and a disclosure. The footer has a plus and neutral text. The
card has an 8 px radius with distinct light and dark borders. The Image items'
DOM band is 155.98 × 112 and the SVG items' band is 150 × 112 under the “SVG
GENERATION” heading. Both have four 28 px rows. The measured item band is 6 px
from the parent border, including the child surface's own inset. The narrow
side decision is based on room, not the viewport preset or theme.

- Trusted pointer movement alone opened either child while the real search
  input kept focus. A second pointer action on the already open Image trigger
  closed the child, leaving the main picker and search open. Outside press
  left neither open. In the selected-draft case Escape dismissed the SVG
  child first and the main picker second, returning to the same draft and
  caret offset 8 with the chip still present. Down Arrow in empty search
  dismissed the hovered Image child without moving focus into it.
- Trusted Space on the chevron opened the main chooser and focused search.
  Pen's guest Tab order skipped both group rows (`tabIndex=-1`) and reached
  Add more providers. A second Tab dismissed the picker. No group keyboard
  navigation was observed from this guest Tab path.
- Image listed Nano Banana Lite, Nano Banana 2.1, OpenAI Image 2.6 Flare,
  and OpenAI Image 2.6 Sunburst. SVG listed pen.dev core, pen.dev pro,
  QuiverAI and Recraft. The groups and all four options in each were visibly
  enabled. Clicking Nano Banana 2.1 or pen.dev pro closed the picker and
  changed the guest-local label on reopening, even offline. No sign-in
  prompt appeared from choosing a label. That is a UI preference witness,
  not evidence that any provider can generate for the guest.
- Add more providers opened Settings → Agents with “Connect your AI provider”
  and “Not connected” visible. The page had the public Sign In affordance
  throughout the chooser tests. The empty Send icon was muted compared with
  a draft but its DOM button was not marked disabled. It was never pressed.
  Credentials, setup actions, authentication, server capability and
  generation were not tested.
- The OpenPencil baseline had normal local saved text models, working
  chevron/search/focus, and a working “Connect more models…” footer leading
  to AI services. In the saved-fixture control trusted input filtered piano
  out, selected cello and kept the draft. Both empty and saved cases
  preserved the document digest, the R110 draft/chip pixels and the
  restored draft IME caret anchor.

Representative clips from the reference and pinned control, not candidate
images:

- [Narrow dark Pen Image](pen-narrow-dark-image.png) and
  [narrow dark OpenPencil baseline](op-narrow-dark-blank.png)
- [Wide light Pen SVG](pen-wide-light-svg.png) and
  [wide light OpenPencil baseline](op-wide-light-selected.png)

## Source change and boundaries

The floating professional chooser now reserves those three measured bands.
Its text catalog still uses the shared provider grouping, search, row hits and
scroll calculation. The Image child flips to the side with room. On desktop,
hover opens it without stealing the search IME. Pointer, keyboard, paint and
accessibility use the same child geometry. Unlike the observed guest Tab
quirk, OpenPencil makes its working Image button a keyboard stop. Enter or
Space opens it, arrows choose a row, and Escape returns from the child before
closing the chooser. Home and the Agent sidebar still use their standard
picker. The R110 composer/chip implementation was not changed.

Image choices are **existing usable local Image Generation profiles**, not Pen
brands. Selecting uses `AgentSettings::set_active_image_gen_profile`, the same
setting as the Images tab. There is no automatic discovery, capability test,
model download, invocation, or activation of the image toggle. Empty Image
opens a message and the existing Images settings destination. Add more
providers opens the existing AI services destination. Ordinary text-model
selection still has no login gate.

There is no local SVG-provider selector/settings route in this source tree.
The SVG row is consequently disabled and says “Unavailable”. It does not
display Pen choices or open a fake provider list. SVG tools/imports and
generic agent-generated SVG are not evidence of such a provider route. The
licensed SVG/image catalogs, backend permissions, and actual generation
remain open and were not assumed from anonymous behavior.

## Replay and verification

Use the build owner's **prebuilt** daemon and the pinned baseline package or a
separately built candidate. The harness clones only a small document fixture
per lane, uses a private daemon bound to port 0 and disposable Chrome
profiles, and rejects 4310/4311/4312. For the baseline run here the prebuilt
package was APFS-cloned to `/tmp/op-r118.yfoyXu/pinned-package`; raw Chrome
receipts and crops are in `/tmp/op-r118.yfoyXu/{pen,op}`. The baseline app's
boot attempts to list built-in AI models, inspect auth status and read
credential policy were denied at request stage. No AI request reached the
private daemon. The optional saved fixture is local-only, contains only
synthetic placeholders, and its loopback provider endpoint cannot be reached.
The Pen probe admits only same-origin public static GETs and freezes network
before any interaction. Other requests (including third-party telemetry and
remote fonts) are denied before delivery. No signed-in profile, real document,
provider, Send, or discovery route is needed.

From the isolated checkout:

```sh
export OPENPENCIL_REPLAY_DAEMON='/path/to/prebuilt/op-host-web-server'
PACKAGE='/path/to/pinned-or-candidate-package'
OUT="$(mktemp -d /tmp/op-r118-replay.XXXXXX)"
R118=docs/testing/r118-model-picker

for lane in narrow wide; do
  for theme in dark light; do
    node "$R118/pen-reference.mjs" "$OUT/pen" "$lane" "$theme" || exit
    node "$R118/replay.mjs" "$PACKAGE" "$OUT/op" baseline "$lane" "$theme" empty || exit
  done
done
node "$R118/replay.mjs" "$PACKAGE" "$OUT/op" baseline narrow dark saved
node "$R118/compact-receipts.mjs" "$OUT/pen" "$OUT/op" > "$OUT/receipts.json"
```

For integration, point `PACKAGE` at the owner-built package on the existing
fixed target and run the same OpenPencil matrix with `candidate` instead of
`baseline`, including the saved narrow/dark lane. `candidate` checks hover
without focus theft, pointer dismissal, the 170 px empty card, disabled SVG,
room-based Image placement, keyboard and pointer Image selection, persisted
local preference, no text-model changes, Images versus AI services destination
screenshots, and the R99/R110 draft invariants. It rejects the baseline hash.
Review the candidate crops and exercise the existing Home/Agent and native
model picker tests alongside the compiled `composer_model_picker` geometry,
accessibility, overflow and draft-retention unit cases.

Worker verification was the four Pen lanes, the four baseline lanes plus the
saved baseline, changed-Rust `rustfmt --edition 2021 --config skip_children=true
--check`, `node --check` for each replay source, `git diff --check`, and
`bash tools/check-file-line-cap.sh`. No Rust/Wasm build, new target, candidate
execution, or release was made by the worker.

## Integrated package

The build owner integrated the worker change as `906e0bfa6`, fixed the
compiled Image selection borrow and shared the remaining popup geometry and
paint dispatch between the hosts. The [compiled candidate matrix](candidate-evidence.json)
passed all five Chrome lanes, with 502 trusted input events. The blank picker
landed at exactly (450.5, 684) and (689.5, 813) with a 240 × 170 size in
both themes. The child opened left on the narrow blank fixture and right on
the wide one. The saved lane chose each synthetic local Image profile by
keyboard and pointer, preserved its chosen text model, and restored the
pinned draft and caret. Existing shared, native and web host model picker
tests ran from the same fixed target.

The gate did not deliver boot-time authentication or AI requests. This proves
the local photo model setting, not provider invocation. Pen's selectable SVG
catalog, signed-in provider settings and actual SVG generation still have no
verified counterpart in this candidate. Browser behavior and native host
test coverage do not imply signed-in or OS-window parity.
