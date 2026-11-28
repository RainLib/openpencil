# R74 · 水平开 Path 的真实 Context

基线 `53f6a327d`。只给 [R71](../editor-open-path-alignment-r71/README.md) 已覆盖的单选水平单段开 Path 增加 Context 区段。它使用 Jian 原有多行输入和 OpenPencil 现有 `NodeContext` 事务，将备注存到既有 `PenNodeBase.explain`。没有增加文件字段、改 `.pen` 导入规则或更换渲染器。

## Pen 公共参考

同一匿名离线合成草稿中的根级水平 Path 与固定 Frame 子 Path，在 1298 × 1029 和 820 × 700、深色 DPR2 都实点过。两条路径均可展开 Context 并键入，普通 Enter 确实插入换行。Escape 没立即使参考 textarea 失焦或清掉屏上的草稿，但切换矩形再切回来会恢复旧值。点出输入提交后，两条路径各自的三行文本仍可在选区切换后找回。

真实 Copy as JSON 的四次外发载荷含 `context` 字符串和完整换行。浏览器内只截获这个选择触发的**外发**文本，没有调用原生剪贴板或读取剪贴板。它是复制数据，不代表完整 `.pen` 文件格式。[框内原始复制结构](pen-outgoing-copy.json)

匿名菜单没有公开 `.pen` 下载项。保持断网重载后没有回到拥有原图层的同一地址，页面显示离线信息且没有原图层，不能据此确认 Pen 的磁盘保存与重开，也不能据此认定备注丢失。[离线重载原图](pen-offline-reload.png)

| 实画 | 1298 × 1029 | 820 × 700 |
| --- | --- | --- |
| Pen 匿名 | [根级空闭合](pen-wide-closed.png) / [框内已写入](pen-wide-note.png) | [根级空闭合](pen-narrow-closed.png) / [框内已写入](pen-narrow-note.png) |
| Chrome CanvasKit | [根级空闭合](web-wide-closed.png) / [冷重开框内](web-wide-cold.png) | [根级空闭合](web-narrow-closed.png) / [冷重开框内](web-narrow-cold.png) |
| Native Skia | [根级空闭合](skia-wide-closed.png) / [冷重开框内](skia-wide-cold.png) | [根级空闭合](skia-narrow-closed.png) / [冷重开框内](skia-narrow-cold.png) |

## 量测与差额

布局高度随真实披露内容变化。按钮行关闭时总高 39 pt，开启后是同一按钮、实际三行输入视口（56 pt）及其内边距，合计 108 pt。没有做一段空白来调绝对位置。有已保存备注的 Path 在重新加载后默认打开，关闭状态本身不保存。矩形的已存在单行 Context 不变。

| 未滚动的逻辑 y | Pen 关闭 / 展开 | OpenPencil R74 关闭 / 展开 |
| --- | --- | --- |
| Context 区段 | 124–163 / 124–232 | 118–157 / 118–226 |
| Context 按钮顶边 | 133 / 133 | 127 / 127 |
| 多行输入 | 无 / 161–217 | 无 / 155–211 |
| Alignment 按钮顶边 | 200 / 269 | 193 / 262 |
| 框内水平 Path Width / Cap 顶边 | 657、703 / 726、772 | 695、741 / 764、810 |

对应状态下，OpenPencil Context 早 6 pt、Alignment 按钮早 7 pt，Width 和 Cap 现在**晚 38 pt**。加入真实区段并不使整个 Inspector 对齐，不消除之前的组件头部、Stroke 内控件或其他节的差异。窄窗正常高度两种状态的 Cap 初始均裁在外面，实滚 100 / 160 pt 后 Chrome 分别测得 y641 / y650，并按实际 Alignment 位置反算偏移。真实点 Width 时 IME 也落在相应输入行。Web 冷重开重新量到展开位置，不是套用展开前的常量。Native 实测相同 Context、Alignment 和短窗焦点。记录见 [结构化量测](measurements.json)。

## 实际产品验收

- 根级与 Frame 子路径有独立的文本。CanvasKit 和 Native Skia 都实测指针、披露焦点、Tab 入多行输入、Enter 插行、中文输入、Esc 保持选择并立即取消草稿、按修饰键加 Enter 提交、点击另一层提交、一次 Undo/Redo。输入内重定位光标没有额外历史项。两宽的实际 Web File Save 下载和 Native 既有文件写入都全页比较，只有两个节点的 `explain` 改变。用两个新 Chrome profile 和两个新 Native 宿主冷开，读回逐行值与展开后的实际位置。[实际下载的可编辑稿](authored.op)
- 820 × 578 的闭合、展开两种情况下都能先滚到真实 Width，再用 Tab 把 Cap 滚到 y542–566。离开 Context 视口后不再有可抢焦点的 Context 控件。[CanvasKit 短窗](web-short-tab.png) / [Skia 短窗](skia-short-tab.png)
- R71 左对齐/居中、Code/Design、Native Motion 和 Interactions 入口、R70 颜色/Width/Cap 及 R44 混选原键路保持。矩形与 Line 在两宽开、滚、折、重开共 32 张配置前后原图逐字节相同。R70 的 `.op`、PNG、SVG 17 份和 R71 对齐 `.op` 原件 4 份逐字节不变。
- 286 项 Rust 测试通过（272 属性面板、11 Native 宿主、3 Native 文件导出），16 次最终产品浏览器回放通过。Native 是实际 Skia raster 宿主，且经过真实 WidgetHost/AccessKit 动作，不是 macOS 前台窗口或系统文件面板。未验证系统读屏、完整长文本键盘操作、移动触屏、Pen 磁盘保存或任何协作线上行为。未改或重跑 MP4，没有改 Slides。

## 复跑

完整原图、文件和可重放输入日志在 `target/r74-open-path-context-receipts`。使用 Chrome 158.0.8127.37 和 Apple Silicon macOS 26.7.3 的同机 Rust/wasm 缓存，Web 服务与 CanvasKit 资产复用已有本地文件。

```sh
out="$PWD/target/r74-open-path-context-receipts"
r64="$PWD/target/r64-open-cap-inspector-receipts"
mkdir -p "$out/pkg-after"
OPENPENCIL_R74_REFERENCE=1 node tools/replay-stroke-geometry-pen.mjs "$out/pen-final"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop"
export OPENPENCIL_REPLAY_DAEMON="$CARGO_TARGET_DIR/debug/op-host-web-server"
OPENPENCIL_R74_SKIA_DIR="$out/skia-context" OPENPENCIL_R70_PANEL_DIR="$out/skia-upstream" \
  OPENPENCIL_R71_SKIA_DIR="$out/skia-alignment" OPENPENCIL_R64_SKIA_DIR="$out/skia-cap" \
  OPENPENCIL_R56_SKIA_DIR="$out/skia-r56" OPENPENCIL_R44_SKIA_DIR="$out/skia-r44" \
  cargo test --locked --offline -p op-host-native --features gl-host,bundled-design-fonts \
  --test open_cap_canvas --test mixed_typography_workspace
cargo test --locked --offline -p op-editor-ui --lib property_panel
OPENPENCIL_R56_FILE_DIR="$out/native-files" \
  cargo test --locked --offline -p op-render-export --test file_open_cap_outputs
export CARGO_TARGET_DIR="$PWD/target/fx04-wasm"
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown \
  --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg-after" \
  "$CARGO_TARGET_DIR/wasm32-unknown-unknown/debug/op_host_web.wasm"
test -e "$out/pkg-after/assets" || ln -s "$r64/pkg/assets" "$out/pkg-after/assets"
export OPENPENCIL_R56_DPR=2
node tools/replay-open-cap-product.mjs "$out/web-context" "$out/pkg-after" context
OPENPENCIL_R74_AUTHORED_DIR="$out/web-context" \
  node tools/replay-open-cap-product.mjs "$out/web-context-cold" "$out/pkg-after" context-reopen
node tools/replay-open-cap-product.mjs "$out/web-upstream" "$out/pkg-after" upstream
node tools/replay-open-cap-product.mjs "$out/web-alignment" "$out/pkg-after" alignment
OPENPENCIL_R71_AUTHORED_DIR="$out/web-alignment" \
  node tools/replay-open-cap-product.mjs "$out/web-alignment-cold" "$out/pkg-after" alignment-reopen
node tools/replay-open-cap-product.mjs "$out/web-cap" "$out/pkg-after" inspector
OPENPENCIL_R64_AUTHORED_DIR="$out/web-cap" \
  node tools/replay-open-cap-product.mjs "$out/web-cap-cold" "$out/pkg-after" inspector-reopen
node tools/replay-mixed-stroke.mjs "$out/web-r44" "$out/pkg-after" edges
```
