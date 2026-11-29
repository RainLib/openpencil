# R220 · Managed Web linked Pen libraries

A linked definition is a `reusable: true` object in a separate
`.lib.pen` source. Pen's documented native file format stores an
alias-to-relative-URI `imports` map and a `ref` instance carries the
component's ID. The previously inspected published consumer uses
`v:C9A2z`, `v:Theme` and namespaced descendant overrides. These were
the format witnesses, not a public Web interaction replay. [Pen file
format](https://docs.pen.dev/for-developers/the-pen-format) ·
[Pen library workflow](https://docs.pen.dev/design-systems/design-libraries) ·
[Published example receipt](../workspace-layout-reference/linked-library-reference.md).

R160 established the projection and two-alias collision fixture. R167
established native file-bound editing and non-flattening Save. The
available-library rail and real desktop insert → Save → cold-open receipt
followed in R172. R174 and R175 staged a new native binding and routed
Libraries + through a picker seam. R181 and R182 reused the existing alias
when Locate repairs its URI. Desktop integration injected the final file
choice for the new picker paths and did not verify system chooser pixels.
[Desktop replay and picker boundary](../workspace-layout-reference/linked-pen-desktop.md) ·
[macOS interaction receipt](../workspace-layout-reference/linked-pen-native-interaction.json) ·
[Locate evidence](../workspace-layout-reference/linked-pen-relocate-reference.md) ·
[Pen repair workflow](https://docs.pen.dev/design-systems/build-a-design-system#update-the-source).

## Implementation boundary

The existing **managed loopback** daemon must be launched with a native
`.pen` consumer. The authorized editor snapshot carries its
file-relative, bounded link data, outside the canonical document.
Components uses that catalogue for qualified instances. The usual
document remains the Undo and Save-request shadow, and the projection
feeds only rendering and hit-testing. Reopen a file to refresh the
source snapshots. The linked Save requires the bound edit and its expected
daemon version, then uses the same native revision checks and byte splice
as desktop. Unsupported edits are not written. Save As and fallback
downloads of the shadow are refused.

On Unix daemons, Libraries + and Locate offer actual regular `.lib.pen`
files below the consumer directory. The browser gets relative labels and a
short-lived version-scoped selection grant, not host paths. The list uses
no-follow directory handles and is bounded by file count, depth and
directory count. The choice is checked again by the native file service.
Both mutations are pending until Save. Locate only offers repair of a
missing declaration and keeps its alias. On other daemon platforms this
picker is not advertised. Pure static browser Open cannot bind sibling
files, and reports that limitation if a picked file declares Pen imports.
Local components and Import UI kit are separate and continue to use their
existing document or kit flows.

Public pen.dev app parity, an operating-system picker in a browser,
live source watching, library removal, collaboration, and faithful
linked Preview/export/share are not established here.

## Integrated replay

Use the integration worktree's existing Cargo output tree, a built
`op-host-web-server` and the staged CanvasKit package:

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib web_canvas_server::linked_pen_routes
bash scripts/cargo-local-verify.sh test --locked -p op-host-web --no-default-features --features canvaskit --lib linked_pen
node docs/testing/r220-linked-web/replay.mjs "$OUT" "$PKG" "$WEB_SERVER"
```

The replay uses temporary synthetic projects and Chromium profiles. It
loads the real WASM, clicks a linked instance in Components, checks
CanvasKit pixels from the sibling's fill and the daemon's authored ref,
and clicks File → Save. It checks that only the consumer changes, that
native precision, escapes and local geometry survive, and that a fresh
daemon and browser restore the ref and its pixels. Separate chooser
phases cancel and stage Add, then move the disposable source within the
project and repair it through Locate while keeping the alias. The replay
writes its PNGs and receipt outside the repo when `$OUT` is external.

In the child worktree the replay was syntax-checked, not executed. The
Cargo tests and package/browser verification belong to the integration
owner and have no pass claim in this receipt.

## Integrated candidate checks

The managed chooser shows directly selectable, scrollable file rows.
Confirm remains disabled until an actual selection. It still returns a
granted index and never reads a browser-selected path. The web accessibility
mirror carries the linked component's qualified reference. The replay
checks that ID before a real click and then checks the authored ref on disk.

The two Rust suites passed (three server route and two Web host tests).
The disposable Chrome replay passed on candidate Wasm
`1b3c866eaf3b83d2d58b41214252db6be7783d509ea53bbcc2bebe850dcb7d0b`
at 1298 × 900 and 820 × 760, DPR 2. It clicked the qualified component,
received Save 200, confirmed the native source and exact decimal and
escape tokens were unchanged, and found the sibling component's actual
CanvasKit fill again in a fresh browser. The wide path also clicked Add,
tested cancel before staging, selected the actual file, saved, moved the
disposable source, cancelled Locate once, then repaired and saved using
the same alias. The relocated cold-open painted 11,468 sampled fill pixels.

These checks used the release Rust output before the final Binaryen
optimization. This candidate did not meet the existing 6 MiB package
limit, was not promoted to the stable preview, and does not establish
public static Web or cloud library support. [Actual replay](candidate.json).

## Front-order regression

On the R233 candidate the same two widths also passed with
`OPENPENCIL_EXPECT_FRONT_REF=1`. This verifies the new instance is
frontmost in the canonical browser snapshot before Save and after cold
open. The same ref is last in the native Pen 2.26 child array, whose order
is reversed. Add, Locate, the alias, original precision, and sibling bytes
are still checked. This candidate also exceeds the release gzip limit and
has not been promoted. [Same-package receipt](../r228-workspace-fidelity/front-drop.json).
