# R285 · Native desktop Pen Save As

Pen's [file guide](https://docs.pen.dev/core-concepts/pen-files#working-with-pen-files)
distinguishes saving an existing file from saving a separate native copy.
Previously, OpenPencil's desktop Save As stopped before the picker for a
file-bound Pen session. Plain Save also required a detached library projection
even on standalone native variants that did not use one.

The desktop File menu and keyboard action now offer a native `.pen` target
for those sessions. The copy writes the representable native authored revision
and rebinds the current open tab. It does not re-create its state, change
the camera, discard history or the Chat draft, or change the original
file. A subsequent Save writes the copy, including a Save following Undo.
The source can also have been edited externally, since the native copy
does not replace it while recovering the in-memory draft.

The original library alias and Ref IDs are preserved. When saving into an
ancestor directory, only manifest URI strings change to continue addressing
the exact same source libraries. A same-named library in the destination
directory is not substituted. The copy preserves relative image and GLSL
references if they resolve without changing the resource, including a
bounded byte-identical resource already in the destination project. It
does not silently copy dependency files or grant paths outside either
project's existing resolution rules.

The destination checks protect other open document tabs and library files.
An authorized overwrite compares the previous destination bytes before
publishing. A new copy is atomically installed without replacing a file
that raced to create the same name. Comparison and publication are not a
transaction over all files in the project.

## Verified

- The linked fixture inserts a real external Ref using a cached library
  origin, forks into an ancestor with a same-named decoy library, and opens
  the copy again. The Ref projects into a real Frame. The source file's
  external edit, both source libraries, the decoy, and the exact original
  precision and escape tokens are intact. Undo restores the rebased
  baseline bytes after Save, and Redo restores the same copied bytes.
- The actual desktop Save As route rejects a parked tab's path and a
  library path, then keeps the current linked projection after a valid copy.
  Reopen independently resolves the original tagged color.
- The actual desktop standalone variant route writes a different folder,
  keeps tab identity, selection, camera and Chat draft, and reopens the
  result. The [saved copy](portable-variants.pen) differs from the
  [input](../r273-pen-variant-files/variants.pen) only in the Tone choice.
  Native Save after Undo restores the input bytes in the copy, without
  changing the input.
- A fresh debug desktop process used a disposable profile and rendered
  all three items from the copied file. The large instance in the
  [rendered witness](large-instance.png) is 202 × 64 px in Skia and has
  the original wildcard fill RGB 23/128/81 and the authored text override.

The fixed-target validation passed 23 linked service/managed-route tests
and 35 desktop tab/linked library tests. The compiled debug runtime was
`target/debug/openpencil-desktop`. No existing preview package was replaced.

```sh
out="$PWD/target/pen-alignment-workspace/r285"
mkdir -p "$out/profile"
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib linked_pen
OP_R285_OUTPUT="$out" bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop document_tabs -- --test-threads=1
bash scripts/cargo-local-verify.sh build --locked -p op-host-desktop --bin openpencil-desktop
OPENPENCIL_DEV_PROFILE_DIR="$out/profile" target/debug/openpencil-desktop --render-shots "$out/portable-variants.pen" "$out/native-render" 1 --full-content
```

These are desktop host and headless renderer checks, not a macOS system
picker driving the editor, or a reopen in a signed-in Pen desktop app.
Native variant structure additions, externally linked variant sets,
Web-native Save As, and automatically relocating a project with missing
relative assets remain separate work.
