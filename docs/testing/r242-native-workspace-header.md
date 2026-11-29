# R242 · macOS workspace capsule widths

Measured the original OpenPencil Release desk fixture in an isolated
macOS window, 1280 × 1130 logical, DPR 2. The background window capture
included the actual macOS traffic-light chrome. The fixture bytes were
unchanged. This checks the dimensions of the dark header capsules, which
do not depend on the different document art, displayed zoom or locale.
The new drawing is not a claim of full workspace or icon parity.

| Capsule | Native before | Native after | Pen nominal width |
| --- | --- | --- | --- |
| Identity and window controls | x 8, 199 px | x 8, 199 px | 199 px |
| Documents | x 215, 807 px | x 215, 827 px | 827 px |
| Actions | x 1030, 242 px | x 1050, 222 px | 222 px |

The source [Pen comparison](r228-workspace-fidelity/README.md) measured
different outline/interior conventions. Its earlier 133 px OpenPencil
identity was **Web**, which correctly has no native window reservation.
The remaining 20 px native discrepancy came from duplicating full screen
in the command capsule while macOS already supplied its window control.
The shared layout now omits that duplicate only in a windowed macOS editor
with native controls. The menu action, native green control, exit target
in fullscreen and browser button remain. The full `top_bar` suite passed
69 tests including button hit targets and the new actual geometry.

A separate action on the original isolated native window opened Comments.
The raster and accessibility tree showed the right pane at
`(992, 56, 280, 1066)` and the left Chat body closed, with the composer
still present. The OS brought the test window forward during that action.
This is an observed layout transition, not a source-level diagnosis of the
left panel state change. A native host regression exercised the exact
Chat tab and Comment action IDs with the same viewport and retained the
open sidebar. It did not reproduce the OS delivery sequence. The test
window was closed. Do not count this as
the combined bundled-library Chat/Comments verification. R238 currently
has no independent bundled Comments authority, and R244 addresses it.
