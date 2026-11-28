# Local two-screen canvas-link acceptance

This is a proposed OpenPencil acceptance contract for a future connector
build, not a Pen reconstruction or a feature already tested. Its
[fixture](two-screen.op) contains two document pages and two ordinary
editable Frames, with no routes or events. No fonts, plugins, URLs, AI,
or external assets are needed.

## Start a disposable local session

From the repo root, use the matching prebuilt release package and Web
server. The daemon prints a fresh loopback port in its startup line.

~~~sh
OUT="$(mktemp -d /tmp/op-r141-local.XXXXXX)"
cp docs/testing/r141-prototype-canvas-reference/two-screen.op "$OUT/scratch.op"
node docs/testing/r141-prototype-canvas-reference/verify.mjs "$OUT/scratch.op" baseline
OPENPENCIL_WEB_BUNDLE_DIR="$PACKAGE" \
OPENPENCIL_CANVASKIT_DIR="$PWD/crates/op-host-web/assets/canvaskit" \
OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER=0 \
  "$WEB_SERVER" --serve-web --managed --port 0 --file "$OUT/scratch.op" --config-root "$OUT/config"
~~~

In a second shell, set `PORT` to the actual printed port and use the same
`OUT`. Open a fresh browser profile. For example, with
`OPENPENCIL_CHROME_BIN` set to your Chrome executable:

~~~sh
"$OPENPENCIL_CHROME_BIN" --user-data-dir="$OUT/chrome" --no-first-run \
  --disable-background-networking "http://127.0.0.1:$PORT/?locale=en-US&theme=dark"
~~~

Start at 1100 × 760, DPR 2, and use the normal 100%
zoom. Repeat the authoring and playback assertions at 760 × 760 with
a fresh copy. Existing R120 can run the registration, Inspector
authoring and Play parts. It **cannot** pass the connector steps.

## Author and play

1. Select top-level Frame **B** on Page B and choose **Context → Motion &
   Interactions → Set as prototype screen**. Register **A** from Page A
   the same way. Expect `/b` for B and `/` for A even when B goes first.
   On B's mint **Back to A** rectangle, set **On tap → Go back** using
   the existing Inspector flow. Do not use Present or the Slides list.
2. On Page A select the gold **Go to B** rectangle itself, not Frame A.
   In the candidate's visible prototype authoring surface, pick up its
   canvas link handle. The preview line must start on that rectangle,
   follow the pointer over blank canvas and distinguish a valid target
   from a non-target. A separate-page target must be reachable without
   treating the current page's canvas at the same coordinates as B.
   A canvas-owned target tray with a real **Page B / B /b** drop target
   is one small proposed UI. Its design and styling are not measured Pen
   behavior. The decorative line alone does not count as a control.
3. During one held drag, press Escape, move and release. Then try dropping
   on blank canvas. Neither attempt should move a layer, clear or
   replace the source selection, create a route, or edit the document
   or history. Verify that the link preview disappears. The two
   gestures must not hide an accidental ordinary move underneath.
4. Drag again and release on **B**'s actual target. The line should
   resolve to the chosen off-page target, and the existing source
   Inspector must now show **On tap → Navigate to /b** with no other
   action. A single Undo removes the new action and the visible
   connection. Redo restores both without adding a second action.
   Only after this Undo/Redo probe, set **Fade** and **800 ms** in the
   existing transition controls. This is an OpenPencil test value.
5. Use **Play**. On A's blue screen, click clear background and confirm
   it does not navigate. Click the gold button and wait for the fade
   to finish. B's magenta screen and mint button now paint. Click the
   mint button and wait for A again. Escape exits Play without editing
   the document. Capture source, held-valid, invalid/canceled,
   committed and Undo/Redo states, plus the three Play screens. This
   is not a frame-by-frame transition-clock benchmark.
6. Use real **File → Save**, require response 200 in browser Network,
   then run the checker below on the actual disk bytes. Start a new
   scratch daemon and fresh profile on those saved bytes, or use a
   fresh profile with a different starter and the actual File Open
   picker. Verify the saved connection appears and replays A → B → A.
   Do not submit an API document write to create or repair this result.

~~~sh
node docs/testing/r141-prototype-canvas-reference/verify.mjs "$OUT/scratch.op"
~~~

The checker requires the precise route and action fields, plus unchanged
IDs, order, node geometry and appearance. It cannot validate the drag,
rendering, pointer ownership or playback by itself. Those observations
must come from the candidate UI.
