# R18 Layers Copy as 回放

仅在桌面式编辑器的 **Layers** 图层行右键菜单，新增 **Copy as → Copy as SVG**。选一条可导出的图层，悬停或点击 Copy as。键盘可用方向键定位 Copy as，按右箭头进入，Enter 执行。左箭头或第一次 Esc 回到 Copy as，第二次 Esc 恢复既有 R8 的图层可见性按钮焦点。点击菜单外只关菜单。减少动态效果时取消缩放和淡入淡出，仍保留悬停识别等待。

SVG 复用选中节点的现有导出与剪贴板文本通道，不走外部服务，不修改图层、选区或 Undo。限单选图层，导出器拒绝的内容不会写入空或替代 SVG。HTML + CSS、HTML + Tailwind、JSON 和 PNG 是已看到的参考项，但本轮不添加未验的语义、图像剪贴板桥或占位动作。常规复制、完整导出、代码检查器、页面和画布右键保持原样。

## CanvasKit 与 Skia

从仓库根目录使用锁定的 Cargo、与锁文件匹配的 `wasm-bindgen`、Python 3、Node.js 和 Chromium。需要时用 `OPENPENCIL_CHROME_BIN` 指定浏览器路径。

```sh
r18_out="$(mktemp -d)"
cargo build --locked --offline -p op-host-web-server
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown \
  --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r18_out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r18_out/pkg/assets"
python3 docs/testing/layer_copy_as_replay.py \
  --daemon "$PWD/target/debug/op-host-web-server" --bundle "$r18_out/pkg" \
  --out "$r18_out/canvas"
node tools/replay-editor-menus.mjs "$r18_out/r8" "$r18_out/pkg"
node tools/replay-layer-tree.mjs "$r18_out/r12" "$r18_out/pkg"
OPENPENCIL_R8_SKIA_DIR="$r18_out/skia" cargo test --locked --offline \
  -p op-host-native --features gl-host --test editor_menus
```

主回放只操作副本 `editor-ux-pair.op` 和临时浏览器 profile。CanvasKit 使用实际鼠标、键盘和语义桥操作。在 loopback origin 上确认本次样稿操作的浏览器写入回执后才读出负载，解析 SVG 并检查图层身份、220×120 裁切和排除同页其他稿件。已有编辑在三种复制输入后一次 Undo 恢复。检查 1298×1029、820×760 及额外 520×760 的左翻，均为 DPR 2；截图和 `receipts.json` 可检视。Native 用 Skia 和真实宿主派发读取待投递文本，不打开系统窗口、粘贴或读屏。

## 匿名参考复跑

以下指令会建立自己专用的匿名浏览器标签。须用刚建的 `PROFILE`，页面加载后符合公开 `app.pen.dev`、可见 “Sign In” 且未登录，再断开**该标签**的网络。不要传入用户的既有稿页或个人浏览器配置。

```sh
orca tab profile create --label 'R18 anonymous Copy as audit' --scope isolated --json
orca tab create --worktree current --profile "$PROFILE" --url https://app.pen.dev/ --json
orca exec --page "$EDITOR" --command 'set offline on' --json
orca viewport --page "$EDITOR" --width 1298 --height 1029 --scale 2 --json
ref="docs/testing/layer-copy-as-reference/reference.py"
python3 "$ref" "$EDITOR" "$PROFILE" "$r18_out/pen-wide"
python3 "$ref" "$EDITOR" "$PROFILE" "$r18_out/pen-wide" --measure wide
python3 "$ref" "$EDITOR" "$PROFILE" "$r18_out/pen-keys" --keys
orca viewport --page "$EDITOR" --width 820 --height 760 --scale 2 --json
python3 "$ref" "$EDITOR" "$PROFILE" "$r18_out/pen-narrow" --steady
```

参考代码只读实际 DOM、WAAPI 和焦点，再用真实 Orca 键鼠操作离线空稿，不读取 Pen 剪贴板或持有外部格式素材。采样首个相应动画帧的时间包括排队和渲染，动画声明时长另读 `timing.duration`。
