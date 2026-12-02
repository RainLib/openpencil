# Desktop bundled-library review

R235 matched the approved raster's artwork to Pen's bundled HeroUI example.
The inspected Pen 1.2.27 renderer used a `pencil:` URI to deny document
writes. Chat, history and Send had independent host and model gates. The
raster did not establish a public-share Chat entitlement or a successful
send. This change follows the bundled-document state, not R228's published
snapshot or the authenticated live collaboration Viewer. The preceding
read-only reference receipt is under `target/r228-pen-reviewer-reference`
in the child worktree.

## What ships

- **File → Open bundled library** opens the original *OpenPencil Starter*
  library in a real tab in the professional desktop editor. macOS also
  exposes the action in its native menu. Switching away parks that tab and
  its Chat sessions. Explicitly opening the library again reselects it.
  Nothing is written to Recent Files just to view it.
- The existing UIKit catalogue in `op-editor-core/src/uikit.rs` (Starter,
  shadcn and imported kits) places component templates, and the file-bound
  Libraries panel resolves a different kind of external `.pen` source.
  Neither is a document binding by itself. The new bundled entry loads one
  fixed embedded OpenPencil `.op`. Its original field log contains native
  text, controls, dialog, table rows, component definitions and instances.
  The sample was authored here for this MIT-licensed repository. No Pen
  application asset, screenshot or user design is in it.
- The short rail keeps Move, Hand, Variables and Find, plus More. The
  bundled desktop route has no independent Comments provider. Native
  threads are authored into the document, so the bundle does not offer
  a fake Comments control. Editable documents and genuine collaboration
  Viewers keep their existing Comments behavior. The usual left Chat
  tab, session disclosure and pinned composer are real and independently
  model-gated.
- **Save** denies source writes before any picker or writer. **Save As**
  uses the normal desktop writer to save an editable `.op`. A current
  success opens the copy as an ordinary tab when idle. If Chat is still
  running or a tab switch is settling the writer, the copy goes to
  Recent Files without interrupting the active tab.

## Authority and coverage

The desktop catalogue calls `EditorState::into_bundled_library` only
after loading its own embedded bytes. The provenance lives beside the
canonical document in transient state, follows a parked tab, and is
neither a collaboration role nor an `.op`/`editorMeta` field. An ordinary
open of the same bytes is editable. The bundle has no bound source path.

`gate_document_action` composes that authority with the existing
collaboration policy. Native mutation routes, the editor command applier,
component and UIKit insertion, the desktop live MCP pump, and direct
shared authoring paths use it or check the same provenance. This includes
the Shader catalogue's **authoring admission**, not the Shader renderer.
The explicit tab-exchange seam still allows navigation without granting
in-place replacement. Starting or joining collaboration is declined on a
bundle, and verified document installation checks provenance independently.

Desktop Chat Send bypasses design generation, variants and the in-app
canvas writer on a bundle. It uses the existing selected provider's
ordinary chat transport and real Stop/status handling. A missing model
does not pick a fallback transport. Chat Apply, MCP commands, sync
replacement and persistent metadata sync remain denied. External
CLI/ACP transports retain their existing provider behavior. This is
an editor write boundary, not a new provider sandbox.

## Evidence and integration remaining

- Authored and normalized bytes passed the real canonical loader using
  the already-built parent `target/debug/pen2op`
  (`70561569e47fbfbac3ee813ba9848622a1e9c34646795e70a0c06e1df89debd1`).
  Both contain 35 native nodes, five reusable definitions, six genuine
  refs and two variables. The Harbor row's distinct “Review” override
  survived. The asset bytes stayed at SHA-256
  `547f9c1a0c7727442d683cca9fcd2388ca41f92ae10a43bf36472d1bd451cc80`.
- Added targeted Rust tests for trusted provenance, the desktop entry
  and Save As round trip, the native rail/pan/Find/Variables, editor and
  library insertion denial, applying a real Chat design block, the
  real session disclosure and model-gated composer, an in-memory Chat
  request, denied gallery authoring and desktop MCP write/sync acks.
  These tests were not built or run in the child.
- Rustfmt, the modified-file 800-line limit and `git diff --check`
  passed. The widget-boundary check reported existing issues in the
  untouched Web Goodies video, linked-Pen, Shader effect source and
  canvas-motion files. The repository-wide duplication check could not
  run because the child has no initialized `vendor/jian/crates`.
- No Cargo invocation, build or new target directory was used. No user
  document, live account, stable preview, Web Figma flow, or Shader
  renderer was changed. The browser's non-wasm
  test branch only ignores the desktop action. No private Pen session
  was used.

In the integrating worktree with its existing fixed build target, run
the `bundle` test filter for `op-editor-core`, `op-host-desktop`,
`op-host-native --features gl-host` and `op-host-services`. Then use a
disposable native profile and open the bundle from the real File menu.
At 40% verify that Chat and its session list coexist with the short
rail, that Hand can pan and Find selects an actual layer, and that
Variables can be inspected. Try editing, dragging, pasting, component
placement, Save, and Chat Apply and compare the pre/post editable tree.
Check no model → no send, then a loopback text-provider send and Stop
with no document writes. Save As to a disposable path, edit and save the
copy, cold open it, then explicitly reopen the pristine bundled source.
The missing provider-backed Comment slot and this native runtime replay
are the remaining user-visible limits. No claim of full Pen parity.

The coordinator imported R238 as `fc9760749`. Targeted fixed-target suites
passed four editor-core, four native host, five service and eight desktop
tests. A current desktop build also succeeded. The 1280 × 1130 native
header [measurement](../r242-native-workspace-header.md) used the editable
comparison fixture, not the bundled route. Real bundled menu interaction,
provider traffic and independent Comments remain separate verification.
