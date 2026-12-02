# Pen missing-library repair

The Pen desktop guide calls for opening Libraries, selecting the missing
entry, using **Locate** to pick the moved `.lib.pen`, and then saving the
consumer. Reconnecting is different from adding a second library. Existing
Card and Button references should stay attached to their original alias.
[Pen design-system guide](https://docs.pen.dev/design-systems/build-a-design-system#update-the-source).

## Evidence from the installed desktop product

Pen `1.2.27` packaged the Libraries panel in ASAR member
`out/editor/assets/index.js`. Its hash matched the member's integrity
metadata at `78a6db99580bad6c2eade66b92ec2911e68854747ad347c521a866a843bcb0c6`.
A bounded, read-only inspection found the dialog near the unique
`libraries.fixBrokenDialog.title` key and the caller near
`libraries.panel.noImported`. REA did not attest the full archive because
an unrelated unpacked native executable disagreed with its ASAR hash.
This observation uses only the independently verified packed member.

| Surface | Static observation |
| --- | --- |
| Missing library row | 28 CSS px tall with the basename, a small red warning, a missing-library tooltip and a hover treatment. Click opens the confirmation. |
| Confirmation | Centered theme-background card, up to 512 CSS px wide. Shared shell uses a black 60% scrim, 24 px card padding, 16 px section gap and an upper-right close control. The specific content disables card animation. |
| Actions | The title is “Locate the missing library?”. Cancel sits on the left and “Locate” with the source name sits on the right. The dialog closes before the single native chooser opens. |
| Selected `.lib.pen` | The replacement is loaded with the old alias. Cancel does not update the file. The renderer groups the rebind as an undoable update. |

An isolated offline Pen launch exposed no usable editor window in this
pass. No claims about native screenshot pixels, OS picker details or
actual interaction timing follow from the static inspection. The user's
existing Pen process and documents were not the target of the repair.

## OpenPencil integration boundary

`8ba13bf38` stages a replacement in the native linked file session,
rewriting only the selected URI string on ordinary Save. The aliases,
existing main and descendant refs and representable pending canvas edits
are retained. If the replacement lacks an old origin, the existing ref is
reported as unresolved. The removed origin is not advertised as a new
component. The file service neither writes the moved source nor silently
refreshes the other linked sources. The fixed target ran 21 loader tests
and 13 linked file-service tests, all passing.

## Desktop confirmation and chooser routing

`9c86bff87` adds the missing row, centered confirmation, and guarded
native file chooser routing. The missing row supports both pointer and
accessibility activation. Cancelling the confirmation or chooser leaves
the source and pending drafts unchanged. Selecting the moved source
remounts the original alias, and desktop Save writes the new URI; a cold
open still resolves the same refs. The five repair cases are part of the
21 passing desktop tab tests. Seven native asset-input and five shared
rail tests also passed on the one fixed Cargo target.

The tests inject the result of operating system file selection. System
dialog clicks and pixels were not verified. The isolated macOS launch of
the rebuilt desktop returned `screen_locked`. Manifest Undo, removal,
opening available sources in another tab, and Web libraries remain
separate interactions.
