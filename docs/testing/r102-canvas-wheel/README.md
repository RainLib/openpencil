# R102 · Professional canvas wheel audit

**Pen defaults to panning a bare wheel.** The existing OpenPencil package zooms a bare vertical wheel and maps Shift+vertical to horizontal pan. Pen’s opt-in **Use scroll wheel to zoom** changes bare and diagonal input to cursor-anchored Y zoom. Ctrl and Cmd also enter that zoom route, but the Cmd-flagged packet saturates at half the magnitude. R100’s exact button/menu stops and working-band centre are a separate, already delivered behavior.

## What was measured

The [anonymous Pen editor](https://app.pen.dev/) was tested in disposable Chrome 158.0.8127.37 profiles on macOS, at 1298 × 1029 CSS px with DPR 1 and 2. Networking was cut before any preferences or synthetic authoring. Two opaque, differently colored rectangles confirmed the exact 100% or 400% starting scale and provided independent screen corners for measuring scale and translation. Snap to objects and the pixel grid were turned off for the witness only. There were 254 matched DPR pairs (508 Pen trials and 568 trusted wheel events), with identical delivered inputs and rounded zoom results in every pair. For example, a CDP packet of 48 at DPR 2 and 24 at DPR 1 both delivered DOM `deltaY=24`. All delivered events were `deltaMode=0`; browser scroll, scale and DPR remained unchanged.

| Actual DOM gesture over the canvas | Pen default, preference off | Pen preference on | Current OpenPencil |
| --- | --- | --- | --- |
| Bare `dy=+24` at 100% | Pan up 36 CSS px, stay 100% | Zoom to 71% | Zoom to 95% |
| Bare `dy=-24` at 100% | Pan down 36 px, stay 100% | Zoom to 129% | Zoom to 105% |
| Pure `dx=+24, dy=0` | Pan left 36 px | No change | Pan left 36 px |
| Diagonal `(+18,-24)` | Pan left 27 and down 36 px | Zoom to 129%, ignore X | Pan left 27 and down 36 px |
| Shift flag, actual `dx=0, dy=+24` | Pan up 36 px, no remap | Zoom to 71% | Pan left 36 px |
| Ctrl flag, `dy=-24` | Zoom to 129% | Same | Zoom to 115% |
| Meta flag, `dy=-24` | Zoom to 118% | Same | Zoom to 115% |
| Alt flag, `dy=+24` | Pan up 36 px | Zoom to 71% | Zoom to 87% |

In Pen, Ctrl/Cmd with X only did nothing, and their diagonal cases depended on Y. A large X (3000) did not reduce zoom with Y fixed at −24. Cmd won when both Ctrl and Meta flags were present. The Ctrl/Meta outcomes at +24 agreed when a matching CDP keydown was sent as well as the wheel modifier flag.

## Best-fit model, not Pen source

- **Pan.** Apply `-(dx,dy) × min(1.5,120 / hypot(dx,dy))` per packet in CSS coordinates, with a zero-vector no-op. This confirms the R81 pan curve, including a single 150-unit packet moving 120 px versus three +50 packets moving 225 px.
- **Zoom.** Multiply current scale by `1 - 0.012 × clamp(dy,-limit,+limit)` per delivered packet. The inferred Y limit is **30** for bare/Ctrl zoom and **15** for Meta. On both DPRs at 400%, +29/+30/+31 produce 261%/256%/256% on the bare/Ctrl route, and +14/+15/+16 produce 333%/328%/328% on Meta. The corresponding negative cases and single packets of 3000 confirmed both plateaus. Shifting the cursor from (657,504) to (796,407) also shifted the zoom anchor. For that second cursor at DPR 2, the pointer-centred prediction was within 0.30 CSS px, versus approximately 35 px for the working-band centre.
- **Fit and timing.** The models predict all 508 displayed results and the measured corners within 1.11 CSS px (95th percentile 0.69 px). The largest paired-DPR difference between independently fitted scale factors was 0.000733. Four delivered −6 packets zoomed from 100% to 132%, versus 129% for a single −24, consistent with multiplying once per packet rather than adding deltas first. In timed single events the new zoom label was observed on rAF around 12.6–15.1 ms after the DOM listener. The first screenshots completed by 100 ms and were within 0.26 CSS px of settled positions. Later samples agreed exactly at the measured edges. No measurable easing tail appeared, but this does not resolve subframe motion or physical gesture momentum.

The Pen switch defaulted off in the fresh profiles. It survived reopening Settings, wrote both Boolean values to `localStorage["pencil-config"].scrollWheelZoom`, and the enabled value remained readable in a fresh same-origin HTML document fulfilled offline by the harness. Ordinary offline navigation to restart the **actual editor** failed with Chromium’s disconnected page, so application startup rehydration was not verified. No network was restored.

## OpenPencil and next change

The optional 50-trial comparison mounted the current package in a private daemon and a scratch document, with no writes to the coordinator checkout, target, actual preview, or design. Chromium itself fetched Wasm SHA-256 `7ac2a104be4262b2c618aca41dd8ecb369571a2d1eadf083e7ed562b9ac76fea` and JS SHA-256 `66e0baea3788eed3aff1fd0f7d29b22f7829610d572996a30bdb50cc07055ea7` in both lanes. Independent response hashes before and after also matched. The observed current Web curve fits the existing `exp(-0.0015 × clamp(gain × dy, ±175))` with gain 1.35 bare and 4 for Ctrl/Meta/Alt. Existing two-axis pan already agrees with Pen.

The smallest follow-up is a persisted **default-off** preference plus a pixel-mode professional editor **canvas-only** route. Keep panel/Play/other consumers and R100’s zoom range and button/menu anchors. Route bare delivered XY to the existing pan code when off, avoid an extra Shift remap, and in zoom routes send the new pointer-anchored scale to the existing exact camera operation. Preserve non-pixel and native behavior until measured. The data are trusted Chromium CDP inputs, including diagonal and Ctrl-flagged wheel events. They are not proof of physical mouse detents, macOS trackpad pinch/inertia, platform-level Shift axis conversion, native hosts, or signed-in persistence.

## Replay

Run from the extracted [replay bundle](r102-replay.zip) with Node 22+, Python 3 and a disposable macOS Chrome. Use `CHROME_BIN` if Chrome is not in the default app location. `models.json` can be regenerated offline from the included raw wheel, keyboard, frame and geometry receipts.

```sh
python3 analyze.py . > models.replayed.json
cmp models.json models.replayed.json

export R102_OUT="$(mktemp -d /tmp/pen-r102-replay.XXXXXX)"
node wheel.mjs 1 full
node wheel.mjs 2 full
node wheel.mjs 1 curve
node wheel.mjs 2 curve
node prefs.mjs
node product.mjs '/Users/will/orca/workspaces/openpencil/feat-对齐pen.dev'
python3 analyze.py "$R102_OUT" > "$R102_OUT/models.json"
```

`full --resume` or `curve --resume` can fill missing cases from an existing partial receipt using another fresh anonymous profile. The optional product step needs the already built package and daemon and compares served response bytes, not checked-out content or port 4310. No build is required.
