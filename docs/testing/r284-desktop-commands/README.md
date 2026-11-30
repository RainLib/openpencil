# R284 · Desktop account and command capsule

## What was observed

The installed Pen app identifies itself as **1.2.27**. The archive SHA-256
is `bd2358de18503aeced02246c3e586f4162c692de0861938ee923748c4d14189f`.
The packed `out/editor/assets/index.js` starts at archive byte 12,689,055 and
contains 11,177,087 bytes. Its SHA-256
`78a6db99580bad6c2eade66b92ec2911e68854747ad347c521a866a843bcb0c6`
and all three block digests match the ASAR member integrity record. The
archive identity was also checked with REA. Only the selected renderer
regions below were inspected. These are zero-based **member byte**
ranges, end-exclusive. No code was executed or extracted to disk.

| Member range | Static observation |
| --- | --- |
| 10,476,902–10,477,053 | Account opens with a billing refresh. Settings opens General. Sign In opens activation. |
| 10,478,495–10,479,415 | Desktop Share requires signed in, an editable scene, cloud sharing enabled and no auto-publish branch. Pending upload and failure have distinct states. The normal Share action opens the dialog. Present and Browser dispatch separate existing actions. |
| 10,890,735–10,891,328 and 10,923,388–10,924,570 | Browser viewer and authoring controls are separate. The read-only viewer does not mount the authoring Share action. Download and comment entry depend on the corresponding per-link capabilities. The browser is not the owner-side comments surface. |
| 11,072,979–11,074,686 | General renders the pressed Light/Dark choice and a language picker with an OS-following choice. |
| 11,169,537–11,170,836 and 11,172,736–11,173,914 | Desktop uses named, 28 px-high controls with 14 px glyphs. Signed-out Sign In, real account summary, conditional Share, Goodies, Settings when there is no account summary, Present and Browser are distinct. The account gets its initial and plan fields from state. Long account/Share captions collapse near a 700 px title-bar aperture. |

Current public Pen docs describe sharing a permissioned, read-only
snapshot, updating it from the original and revoking the link. They also
describe Settings → Account and Settings → General, and distinguish
slide Present from Browser presentation. These are current product docs,
not a signed-in replay of this installed build.
[Sharing](https://docs.pen.dev/core-concepts/sharing) ·
[Authentication](https://docs.pen.dev/getting-started/authentication) ·
[Interface](https://docs.pen.dev/core-concepts/pencil-interface#settings) ·
[Presentations](https://docs.pen.dev/core-concepts/presentations)

### Geometry and earlier pixels

The supplied dark reference and its matched comparison were 1280 × 1130
logical, DPR 2, 40% zoom, with Chat and Comments. The supplied image
is not in this repository. Its actual account role, name, share permissions,
and backend state cannot be inferred from the screenshot. The checked-in
[catalogue comparison](../starter-component-catalog/README.md) records the
matched art and panel samples. Its published native PNG is a 1280 × 1130
derivative, not the original 2560 × 2260 measurement raster.
[Workspace layout](../workspace-layout-reference/README.md) records the
floating regions. The [R282 wide raster](../r282-desktop-tab-strip/wide.png)
is a full 2560 × 2260 native offscreen comparison, and its
[compact counterpart](../r282-desktop-tab-strip/compact.png) is 1640 × 1520.
In all three checked-in references the dark right capsule samples
`#18181b` at logical `(width − 50, 10)`. In the two R282 rasters
`(width − 3, 25)` samples the authored `#f5f5f5` stage. These probes describe
prior OpenPencil raster output, not new measurements of proprietary pixels.

R284 keeps macOS native traffic-light ownership. At 1280 pt, windowed
macOS allocates 199 / 827 / 222 pt at x = 8 / 215 / 1050 and y = 7 with
38 pt height. At 820 pt the right capsule stays 222 pt when the same
commands fit. At 640 pt it can contract to 208 pt with icons, leaving
a separate document aperture. When all three are available, Gift,
Present and Browser remain 28 pt targets, trailing at x = width minus
98 / 70 / 42 respectively, y = 12. Shell-specific fullscreen controls
use only the available space and never replace the macOS window dots.
These are OpenPencil geometry assertions, not pixel identity claims.

## Capability matrix

| Mode | Account and preferences | Collaboration / Share | Remaining commands |
| --- | --- | --- | --- |
| Native editor, no account or collaboration bridge | No dead Sign In or account badge. Settings, Light/Dark and Language remain. | No Share or idle Collaboration target. The separate native File → Share… HTML export keeps its existing host guard. | Gift opens Asset Center. Play invokes the normal Preview or slideshow. Globe requires the native Browser sidebar capability. Quick Export remains. |
| Native editor, linked account service but signed out | Sign In opens the existing sign-in modal. It does not start browser pairing by itself. Settings and preferences are independent. | No Share. Where collaboration reports SignInRequired, the existing Collaboration entry leads to its sign-in state. | Same native controls and gates. |
| Native editable file, signed in and collaboration ready, no session | Real avatar/initial leads to the account menu. Settings there opens the existing Account tab. Settings → System still exposes Appearance. The separate Language picker uses its existing locale state. | **Share live session** opens the existing Create surface without starting a session. Only the explicit Create or LAN control queues its real runtime request. Cancel returns to the existing Create/Join chooser. | Same native controls. No account plan, payment CTA or Web MCP token row. |
| Live editor session, authenticated owner with an invite or LAN address | Same account and preference gates. | **Share live session** reopens the existing session pane with its actual owner-only copy affordance. No new link is fabricated. | Same native controls. |
| Guest, viewer, active owner without an invite/address, reconnecting/ended or non-ready transport | Same independent account gate. | No live Share label. Existing Collaboration status/recovery stays reachable when its model exposes it. Guests do not gain owner copy affordances. | No role-based escalation. Browser still requires an idle, editable workspace. |
| Trusted bundled catalogue / published-style native review | Real account entry and local preferences still work when available. | No Share or idle session launcher from the trusted mounted bundle. Save As remains the way to work on an editable copy. | Asset Center and Preview remain available. Browser retains its existing read-only gate. |
| Presentation, Studio or Works reader, touch, Web or IDE embed | Existing host-owned chrome and routes. | No new desktop-only live Share entry. No new Pen-style snapshot upload, cloud permission, or public link feature. | No new capabilities are inferred from the desktop title bar. |

Tab and Shift+Tab walk the visible desktop command row from an idle
canvas and return to the canvas at its ends. Enter or Space activates
the focused target. The host rechecks exposure against the live mode and
the popup that owns input. In the account and keyboard-opened collaboration
menus, Tab or arrows choose an available action. In Language, arrows or Tab
choose an actual catalog entry. Esc still leaves
Preview, and the Preview keyboard shortcut is unchanged. AccessKit exposes
the same header targets and bounds, including Sign In versus Account and
live Share versus Collaboration. Goodies keeps its existing dialog and
semantic actions. The deeper collaboration and account overlays are not
claimed to have new complete screen-reader coverage.

## Replay

Run source verification without opening Pen:

```sh
python3 docs/testing/r284-desktop-commands/inspect-reference.py
```

Run the headless fixtures from the integration worktree with its existing
Cargo target. None starts a network, writes a real account profile, opens a
native window or drains the collaboration request to a transport.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib top_bar
OP_R284_OUTPUT="$PWD/target/pen-alignment-workspace/r284/native" bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib desktop_commands -- --test-threads=1
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib top_bar
```

The fresh tests cover command geometry at 1280, 820, 640 and a larger
window, state- and role-based Share guards, stale semantic requests, a
real queued collaboration intent, Account/Settings, theme, locale,
Goodies, Preview and Browser. The native offscreen Skia test renders
the **header component** at DPR 2 on `#f5f5f5`. It verifies a visible
focus ring changes only pixels within 1.5 pt of the real Share target.
Set `OP_R284_OUTPUT` to save focused frames for inspection. Compare the
right capsule separately from the old full-workspace pictures. The test
does not render native window dots or claim a new 40% full-workspace
match.

## Integrated verification

Both desktop changes were tested together in the main worktree with the
same Cargo target. The shared UI passed 72 tests, the native top-bar and
command suites passed 17 and 6 respectively, and the desktop document-tab
suite passed 41. The Play test enters the existing runtime through its
semantic action and verifies that Escape returns after the device transition
settles, without changing the document. The combined R283 drag and release
replay still changed no pixel below device row 79 and ended with identical
finished and idle frames.

- Header Skia capture with the real Share focus shape and a fixture account
  at [1280 pt](commands-1280.png), [820 pt](commands-820.png), and
  [640 pt](commands-640.png), all DPR 2.
- [Combined motion and command frame](workspace-settled.png), with an
  anonymous local desktop profile and a synthetic rectangle document.
- [Combined motion pixel receipt](motion-pixels.json).

The workers' patches were verified in the integration branch. Both agent
terminals were released and their clean Orca worktrees removed, with the
branches retained. The build reused one fixed Rust target.

The later production package check caught catalog drift for the new live
Share label. The other 13 locales and the two key counts are synchronized in
`a2b65dec4`. The full staged package passed the original gate during
[R286](../r286-native-variant-instances/README.md#integration-result).

Still unverified here are macOS WindowServer and VoiceOver delivery,
actual Pen account/share runtime, OpenPencil sign-in, real relay/LAN
creation and invitation delivery, and any Pen-style snapshot lifecycle.
