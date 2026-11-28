# R71 · 水平开路径的可用对齐

从 `09a0bfaa8` 接续 [R70](../editor-open-stroke-upstream-r70/README.md)。这里只接 **Alignment**。符合实测范围的单选水平单段 Path 复用共用 Inspector 的六个对齐按钮。根级没有容器作参照，六个按钮实际禁用，不能命中动作或写入历史。直接位于固定尺寸、无流布局的普通 Frame 内才可对齐。没有把 Path 迁入完整矩形模板。

## 匿名 Pen 参考

在一次新建、匿名且离线操作的草稿里画水平两锚点开路径，一条根级、一条在既有 Frame 内。观察深色、DPR2、1298 × 1029 与 820 × 700，记录真实控件、按压、焦点、位置和切换选区后的值。原始资料从 [R70 的同类合成参考](../editor-open-stroke-upstream-r70/README.md) 延续，不操作既有用户文件。

| 确认项 | 根级 | 现有 Frame 内 |
| --- | --- | --- |
| Alignment 六按钮 | `disabled=true`，实点 Align left 时 X 仍为 `65` | 六项可用，实点 Align left 把 X 从 `318` 改为 `0`，Y 为 `218.5`，Undo 恢复 `318`，两宽都测到 |
| Context | 可打开真实 `Context information` 多行输入 | 同样可打开，两条路径各有独立的值，真实键入后切换矩形再回来仍可见各自的值 |
| Create Component | 看到了正常按钮，非 HTML disabled | 同样可见且非 HTML disabled。本轮不点击，不推断组件创建与回退 |

Context 首次闭合时为 y124–163，打开后约 y124–232，输入盒 `191 × 56`。从空披露到展开时 Alignment 顺移约 69 pt。窄窗样本承接同一次已写匿名草稿的备注，初次采样就显示展开。选区切换仍可找回两条各自的备注，但没测 Pen 保存重开或历史。本轮不把这个多行披露接成现有矩形单行 `explain` 的假等价，也没有补造 Create Component。

| 实画 | 1298 × 1029 根级 / 框内 | 820 × 700 根级 / 框内 |
| --- | --- | --- |
| Pen 匿名 | [根级禁用](pen-wide-root.png) / [框内实点](pen-wide-nested.png) | [根级禁用](pen-narrow-root.png) / [框内实点](pen-narrow-nested.png) |
| CanvasKit | [根级禁用](web-wide-root.png) / [框内键盘](web-wide-nested.png) | [根级禁用](web-narrow-root.png) / [框内键盘](web-narrow-nested.png) |
| Native Skia | [根级禁用](skia-wide-root.png) / [框内键盘](skia-wide-nested.png) | [根级禁用](skia-narrow-root.png) / [框内键盘](skia-narrow-nested.png) |

## 量测和范围

| 水平 Path，未滚动 | Pen，Context 闭合 | OpenPencil R70 | OpenPencil R71 |
| --- | --- | --- | --- |
| Alignment 区段 | y163–239，控件 y200 起 | 无 | y118–194，控件 y154–178 |
| 颜色 / Weight 或 Width / Cap 顶边 | 611 / 657 / 703 | 534 / 580 / 626 | 610 / 656 / 702 |

新增的是实测 76 pt 的**有动作的区段**。水平 Path 的 Width 与 Cap 在未滚动时只早 1 pt，但这不是整个 rail 对齐。Alignment 本身仍早约 45 pt，且 Pen 的 Context、组件头部、样式与控件集不同。R71 不移动这些邻区来凑总高。矩形的原有共享 Alignment 仍在原位，保留 Motion、Code 与 R70 绘制范围。完整 [量测](measurements.json) 还包括两端宽窗实画内三个背景与描边探针，随 Left 和 Center 变化，不以提交字段代替截图像素。

所测 [.op](../fixtures/editor-open-path-alignment.op) 有普通 Frame、两条水平 Path、填充矩形与真实对角 Line。只覆盖显式直段几何和有限尺寸，允许真实 Pen 工具生成的水平 `height=0`。根级与可编辑固定 Frame 的禁用／可用由同一布局和动作判定。没有从 Pen 对角 Path 推断 OpenPencil Line，也不示范曲线、多段或混选的 Path Alignment。Motion / Interactions / Code 仍由通用路径实现。其他布局、动效／镜头、线上协作、字段格式和渲染器未改。

## 回放验收

- CanvasKit 指针实点 Left、Tab 到 Center 后 Enter。Native 走真实 `WidgetHostNative` 指针、AccessKit Focus 和 Enter。两端在两宽分别确认根级无变更、框内 X `50→0→55`、每次动作一笔 Undo/Redo。点击已经对齐的边不增加历史。实际 Web File Save 校验整页，两个新浏览器 profile 冷开 [下载原件](aligned.op)。Native 走 File Save 队列、既有项目写入与全新宿主加载，没有声称测了 macOS 文件面板或前台窗口。
- 切换根级、矩形、Line、混选与无选区，Path 按钮没有越界或残留焦点。实际 Code/Design 往返有效，Native 实点 Motion、Interactions 的新增菜单，并在关闭后确认文件不变。
- 同一 R70 合成稿对比，矩形和 Line 的开、滚、折、重开共 32 份截图逐字节相同。浏览器与 Native 宿主在 820 × 578 继续真实 Width → Tab → Cap，Cap 被滚到 `y542–566`。保住 R70 颜色/Width/Cap 编辑、即时绘制、精确撤销和冷开；R44 两宽混选回放通过。逐字节比较 R70 原件，实际 Web `.op`/PNG/SVG 与 Native `.op`/配置 PNG/SVG 共 17 份相同。
- 285 项 Rust 测试通过，包括 272 项属性面板测试、10 项 Native 宿主测试和 3 项配置文件导出测试。12 次最终实际浏览器回放通过（两宽对齐、独立 profile 冷开、上游量测、Cap 编辑与冷开、R44 各两次）。未重跑 MP4、前台 OS 窗口、触屏或系统读屏。

## 复跑

完整实画、下载原件、受信输入事件及日志在 `target/r71-open-path-header-receipts`。Chrome 158.0.8127.37 的 CanvasKit 和 Apple Silicon macOS 26.7.3 上真正的 Native Skia raster 宿主，不是 OS 前台窗口。用原来的只读缓存和工具，无需改渲染器或放映功能。

```sh
out="$PWD/target/r71-open-path-header-receipts"
r64="$PWD/target/r64-open-cap-inspector-receipts"
mkdir -p "$out/pkg-after"
OPENPENCIL_R71_REFERENCE=1 node tools/replay-stroke-geometry-pen.mjs "$out/pen-final"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop"
export OPENPENCIL_REPLAY_DAEMON="$CARGO_TARGET_DIR/debug/op-host-web-server"
OPENPENCIL_R71_SKIA_DIR="$out/skia-alignment" OPENPENCIL_R70_PANEL_DIR="$out/skia-upstream" \
  OPENPENCIL_R64_SKIA_DIR="$out/skia-cap-edit" OPENPENCIL_R56_SKIA_DIR="$out/skia-r56" \
  OPENPENCIL_R44_SKIA_DIR="$out/skia-r44" \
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
node tools/replay-open-cap-product.mjs "$out/web-alignment" "$out/pkg-after" alignment
OPENPENCIL_R71_AUTHORED_DIR="$out/web-alignment" \
  node tools/replay-open-cap-product.mjs "$out/web-alignment-cold" "$out/pkg-after" alignment-reopen
node tools/replay-open-cap-product.mjs "$out/web-after-r70" "$out/pkg-after" upstream
node tools/replay-open-cap-product.mjs "$out/web-cap-edit" "$out/pkg-after" inspector
OPENPENCIL_R64_AUTHORED_DIR="$out/web-cap-edit" \
  node tools/replay-open-cap-product.mjs "$out/web-cap-cold" "$out/pkg-after" inspector-reopen
node tools/replay-mixed-stroke.mjs "$out/web-r44" "$out/pkg-after" edges
```
