# R269 · Exploration lineage and whole-design count

Pen's [AI Agents guide](https://docs.pen.dev/core-concepts/ai-agents#generate-alternatives)
describes 1–6 parallel generations and 1–5 additional sequential
iterations, each building on the previous result. A prior
[signed-out UI capture](../r88-agent-team/evidence/pen-public.json) also shows
the parallel 1–6 strip and **Iteration mode** choices **Layout**, **Style**,
and **Creative**. The public guide and capture do not verify signed-in
generation, provider capacity at 5 or 6, or private implementation.

## Before the change

OpenPencil created independent boards in schedule order. The probe
selected two sequential versions in the real composer with separate
loopback models. A genuinely committed before B and peak provider
concurrency was one. Neither B's planner nor its generator received the
unique text A actually authored, and both requests still instructed the
model to create an independent direction. The same browser switched to
**Build separate versions** and found 2–4 enabled and 5–6 disabled.
The [archived baseline](baseline.json) remains unchanged. To reproduce it,
use `probe.py` with the pre-R269 editor package and daemon.

## Current behavior

In Run Settings, **Explore multiple variations one by one** offers Off or
1–5 additional results. The first board runs through the existing design
pipeline. Subsequent candidates receive the editable layers of the last
successful canvas commit in both planning and editing, including real layer
IDs. They change a private copy and receive new live IDs on admission. A
failed validation or an accepted stop leaves the last good board as the
next candidate's predecessor.

- **Layout** can rearrange existing layers and use unstyled groups. It
  keeps content and visual treatment on the retained design.
- **Style** requires an actual appearance change in the edited layers.
- **Creative** requires a named outside inspiration in planning and a real
  change to the authored design. A model's claim is not a guarantee of
  the quality of its interpretation.

Independent parallel directions do not receive a predecessor. Normal
split-screen workers remain a separate route. Sequential exploration remains
restricted to eligible local models on Desktop or Local/Managed Web. It
does not add Online/Hosted generation, use of business providers, or an
equivalence claim for Pen's signed-in editor. The replay uses deterministic
loopback model responses, not a test of commercial model output quality.

## Replay

Use the staged editor bundle and actual daemon. The replay observes real
CanvasKit pointer/key input, real HTTP providers and the daemon's streamed
commits. It does not replace the requests, responses or editor state with
browser mocks. Only derived test facts are retained, not full prompts or
credentials.

```sh
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r269-variation-lineage/replay.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out target/pen-alignment-workspace/r269-release-lineage
```

## Optimized candidate results

The same optimized package passed at 1280 × 1130 and 820 × 640 CSS pixels,
both DPR 2. [Explore choices](evidence/explore-options.png) ·
[Creative on a narrow window](evidence/creative-narrow.png) ·
[Six per-version model selectors](evidence/six-models-wide.png)

| Run | Observed real result |
| --- | --- |
| Layout | B's two Ember requests received Azure A's actual title, color and spacing. B changed the gap from 12 to 38, preserving the title and fill. |
| Style | B used the same authored title and gap, with the fill changed to `#E18966`. |
| Creative | Six real boards landed. Every planner and editor from B through F saw the title that its immediate predecessor actually changed. |
| Active Stop and failed edit | B made no live write in either run. C edited A. B's real Stop returned 202, and its loopback peer observed a closed socket. The failed edit was retried once without landing. |
| Five and six parallel | All requests overlapped at peaks of five and six. The later per-slot model selectors changed the providers handling those slots. No parallel model received a predecessor. |
| Persistence | File → Save returned 200. A clean daemon and fresh browser profile reopened all 25 committed variants with unchanged title, gap, fill and IDs. |

[Browser and provider facts](evidence/lineage.json) ·
[Same-candidate release checks](evidence/release.json)

Desktop's real host pump and loopback transports verified Style inheritance
and skipping a queued direction. Native Skia verified shared Run Settings
input and focus at two widths. This is not an OS window or IME test. The
same optimized Web package also passed stale-save protection, agent
conversation switching, the bundled component library and comments, and the
routed Canvas Fade regression. Editor Wasm is 6,288,199 bytes gzip, 3,257
bytes below the unchanged cap. No stable preview was replaced.
