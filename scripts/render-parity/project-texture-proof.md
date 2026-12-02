# Scoped project textures

The [editable fixture](../../crates/op-host-services/tests/fixtures/project-shader-texture.op) uses the same four sources in an image-child shader fill (left) and a shader effect (right). Local and explicitly granted sibling-directory PNGs have different colours on their left and right halves. The PNGs are generated from flat RGBA values, and no external design file is needed.

| Row | Authored source | Expected result |
| --- | --- | --- |
| Local | `./素材/纹理.png` | A file-bound open grants its containing directory. A browser-opened file on its own grants no images. |
| Project | `../共用/%E7%BA%B9%E7%90%86.png` | Bound only when the enclosing project directory is explicitly granted. The URL remains escaped exactly as authored. |
| Outside | `../../外部/诱饵.png` | Never bound by either grant above. Does not draw the synthetic decoy PNG. |
| HTTP | `http://127.0.0.1:18842/cors-image.png` | Independent of the file grant. The CanvasKit editor in this fixture does not load this URL, even though a test-only browser CORS fetch succeeds. No proxy or new network capability is involved. |

The existing paint fallback is the authored solid fill fallback or a pass-through effect. Linked image bytes live in the render snapshot, not the document, undo history, or controlled review. If those bytes describe an SVG, the native decoder accepts its embedded media but does not resolve additional file references. Static SVG export keeps its texture diagnostic. A saved copy preserves every `url` value byte for byte in UTF-8. Browser folder grants apply to the current open document. Opening the saved standalone file again needs a new grant.

## Reproduce

Build the pinned `op-host-desktop` and wasm32 `op-host-web` with CanvasKit. Keep the two daemon ports and the fixture HTTP port on loopback. The following assumes the workspace's default Cargo target directory.

```sh
proof_dir="$PWD/target/fx03-image-texture-receipts"
python3 scripts/render-parity/project-texture-proof.py --output "$proof_dir" stage
wasm-bindgen --target web --out-dir "$proof_dir/site/pkg" target/wasm32-unknown-unknown/debug/op_host_web.wasm
bash tools/stage-web-assets.sh "$proof_dir/site/pkg/assets"
export OPENPENCIL_WEB_BUNDLE_DIR="$proof_dir/site/pkg"
export OPENPENCIL_CANVASKIT_DIR="$PWD/crates/op-host-web/assets/canvaskit"
export OPENPENCIL_DEV_PROFILE_DIR="$proof_dir/profile"
project_file="$proof_dir/fixture/project/board/shader-project.op"

target/debug/openpencil-desktop --serve-web 18840 "$project_file" --host 127.0.0.1
# In another shell with the same variables, explicitly grant the project:
target/debug/openpencil-desktop --serve-web 18841 "$project_file" --asset-root "$proof_dir/fixture/project" --host 127.0.0.1
# For evidence collection and the isolated HTTP positive control:
python3 scripts/render-parity/project-texture-proof.py --output "$proof_dir" serve
```

1. Open both ports at `/pkg/project-texture-proof.html`. The harness mounts the actual editor, with its own same-origin daemon snapshot and product menus. Wait for `html[data-fx=ready]`. Call `await fx.evidence("file-bound", true, false)` on 18840 and `await fx.evidence("project-root", true, true)` on 18841. The result records whether the display is GPU, its DPR and interior pixels. The accompanying PNG is a sampled display crop, not an export.
2. Use File → Save on the file-bound editor and copy the saved document to `web-saved.op` in the receipt directory. Restart the original daemon with the saved file. After reloading the browser, call `await fx.evidence("reopened", true, false)`.
3. For the browser-only path, call `await fx.dropAuthored()` and `await fx.evidence("unbound", false, false)` on 18840. Use File → Link project assets and choose **fixture/project** only. Call `await fx.evidence("folder", true, true)`. `fx.allowFolderAutomation()` can expose the real directory input before opening the menu for a browser tool that can upload directories. It does not synthesize the input's files.
4. Optionally call `fx.captureSaveAs("web-folder-saved.op")` before File → Save As. `await fx.reopenSaveAs()` reopens that actual download. The shader will use its fallback until the folder is granted again. `await fx.corsControl()` fetches and decodes the independently hosted local PNG as a browser transport control, without installing it into the editor.
5. Collect exact daemon PNGs at 1× and 2× through the existing request-only bindings. The command below reads a same-origin loopback snapshot, it does not ask the daemon to read another path.

```sh
python3 scripts/render-parity/project-texture-proof.py --output "$proof_dir" exact \
  --origin http://127.0.0.1:18840 --label daemon-file-bound --bound './素材/纹理.png'
python3 scripts/render-parity/project-texture-proof.py --output "$proof_dir" exact \
  --origin http://127.0.0.1:18841 --label daemon-project-root --bound './素材/纹理.png' --bound '../共用/%E7%BA%B9%E7%90%86.png'
OPENPENCIL_RENDER_NO_FETCH=1 target/debug/openpencil-desktop --render-shots "$project_file" "$proof_dir/native-1x" 1
OPENPENCIL_RENDER_NO_FETCH=1 target/debug/openpencil-desktop --render-shots "$project_file" "$proof_dir/native-2x" 2
mkdir -p "$proof_dir/fixture/unbound"
cp "$proof_dir/authored.op" "$proof_dir/fixture/unbound/shader-project.op"
OPENPENCIL_RENDER_NO_FETCH=1 target/debug/openpencil-desktop --render-shots "$proof_dir/fixture/unbound/shader-project.op" "$proof_dir/native-unbound" 1
python3 scripts/render-parity/project-texture-proof.py --output "$proof_dir" verify
```

Collect the 18840 exact output before the browser-only open in step 3 unbinds it. The final check uses FFmpeg to verify the PNG probes and the saved URLs. The targeted Rust tests run with `cargo test --locked -p op-editor-core -p op-host-services --lib project_images`.
