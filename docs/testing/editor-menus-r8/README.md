# R8 · Primitives 和 Layers 行菜单

从父分支 `da0990338` 重构。R1 工作区几何及 [R1 回执](../editor-workspace-r1/README.md)、[R4 回执](../editor-run-settings-r4/README.md)保持原样。参考取自父工作区匿名编辑器归档中的 S01、O03、O04、motion-map 和原始 JSON。这里保留[参考截图](reference/)及[带原始 SHA-256 的帧摘录](reference/pen-menu-motion.json)。未读取、打开或修改用户的 Pen 原稿，也未登录取证。

## 已对齐及验证范围

坐标为 CSS px，顺序为 `(x, y, w, h)`。浏览器使用真实 CanvasKit 和 DPR 2 backing store。

| 状态 | Pen 1298 × 1029 | CanvasKit 1298 × 1029 | CanvasKit 820 × 760 |
| --- | --- | --- | --- |
| 主绘制按钮 / 独立 chevron | 分开，chevron (398,432.5,28,12) | 分开，chevron (398,432.5,28,12) | 分开，chevron (398,298,28,12) |
| Primitives 打开 | (436,432.5,185.87,206) | (436,432.5,185.875,206) | (436,298,185.875,206) |
| Primitives 随闭合侧栏移动 | 本轮未取新 Pen 结果 | (50,432.5,185.875,206) | (50,298,185.875,206) |
| Rectangle 行右键菜单 | 点击 (199,186)，根 176.44 × 454 | 点击 (199,274)，根 176.4375 × 233 | 点击 (199,274)，根 176.4375 × 233 |

- **S01 / O03** — chevron 只打开菜单，主按钮仍切换真实绘制工具，边界命中也独立。Primitives 保留图标、当前选择标记和快捷键。Web 的附加生成器可继续滚动或用键盘访问，不撑高七行菜单。两种宽度都通过键盘选 Ellipse 和真实画布拖绘，再撤销。回执中的 `n100` 都是实际 daemon 共享文档里的可编辑 58 × 44 椭圆。
- **O04** — 右键菜单使用实际点位，宽度与参考一致。仓库样稿包含 Pages 区，因此 Rectangle 行的 y 不等于 Pen 归档。选择同一行后，鼠标打开、Esc 回到同一行真实可访问的眼睛控件，保持图层可见和选中。回放也验证禁用的单选 Group 不执行，随后用键盘进入 Rename、用实际 IME 改名，再用 Undo 恢复。共享文档实际读到了 `Rectangle R8` 和恢复后的 `Rectangle`。
- **开关动效与焦点** — 两根菜单各自 150 ms `cubic-bezier(0.4,0,0.2,1)`，从 opacity `0` / scale `.95` 到 `1` / `1`，关闭反向。Primitives 从 chevron 右上锚定，行菜单从点击点左边缘及其 5 CSS px 内侧锚定。画、命中和可访问矩形使用同一投影。焦点进场进入真实菜单，Esc 完成退场后才移交。两种宽度的降动都无中间缩放帧，相机探针及 Skia 原生宿主的 viewport 状态不变。
- **已有模态** — 两种宽度分别打开 Goodies、Dashboard、Run Settings 后尝试对底层 Rectangle 右键，均由原模态保有优先级，自己的 Esc 仍有效。另复跑了 R4 的 CanvasKit 双层 Esc、IME、降动和模型选择回归。

这不是全菜单内容或整窗的逐像素一比一。Primitives 保留 OpenPencil 的 Line、Pen、图标、图片/SVG 和已有的生成器入口，不把它们称为 Pen 的 Script 或 Figma 同款。行菜单保留产品已有的 Rename、Duplicate、可用的编组及布尔操作、组件动作、锁定、可见性和删除，未用占位选项填出 454 px 菜单。未验证 Copy as 二级、其他画布右键来源、Pen 登录态、OS 原生窗口及读屏器。页面和画布旧菜单未迁移到行菜单的 R8 样式和动效。SVG 的现有路由保留，这轮端到端验证的是绘图。

## 屏幕和逐帧回执

稳定帧是 Chrome 保存的 DPR 2 画布全屏图。中间帧来自同一次开关的 Chrome compositor screencast，按 CSS 尺寸导出，和 rAF 投影矩形、可信输入事件相互对照。焦点样式和帧分辨率不同，不能和归档直接做像素差。Skia 测试另在真实 raster canvas 取样，核验 75 ms 的 alpha 混合。

| 阶段 | Pen 归档 | CanvasKit 1298 × 1029 | CanvasKit 820 × 760 |
| --- | --- | --- | --- |
| Primitives 前 | — | [起态](canvas/canvas-1298-primitives-before.png) | [起态](canvas/canvas-820-primitives-before.png) |
| Primitives 进场 | [稳定](reference/primitives-open-after.png) | [中间](canvas/canvas-1298-primitives-enter-mid.png) · [稳定](canvas/canvas-1298-primitives-open.png) | [中间](canvas/canvas-820-primitives-enter-mid.png) · [稳定](canvas/canvas-820-primitives-open.png) |
| Primitives Esc | [恢复](reference/primitives-escape-after.png) | [中间](canvas/canvas-1298-primitives-exit-mid.png) · [恢复](canvas/canvas-1298-primitives-escaped.png) | [中间](canvas/canvas-820-primitives-exit-mid.png) · [恢复](canvas/canvas-820-primitives-escaped.png) |
| Layer 行右键前 | — | [起态](canvas/canvas-1298-layer-before.png) | [起态](canvas/canvas-820-layer-before.png) |
| Layer 行菜单进场 | [稳定](reference/layer-context-open-after.png) | [中间](canvas/canvas-1298-layer-enter-mid.png) · [稳定](canvas/canvas-1298-layer-open.png) | [中间](canvas/canvas-820-layer-enter-mid.png) · [稳定](canvas/canvas-820-layer-open.png) |
| Layer 行菜单 Esc | [恢复](reference/layer-context-escape-after.png) | [中间](canvas/canvas-1298-layer-exit-mid.png) · [恢复](canvas/canvas-1298-layer-escaped.png) | [中间](canvas/canvas-820-layer-exit-mid.png) · [恢复](canvas/canvas-820-layer-escaped.png) |
| 实际编辑回执 | — | [改名](canvas/canvas-1298-renamed.png) · [椭圆](canvas/canvas-1298-drawn.png) | [改名](canvas/canvas-820-renamed.png) · [椭圆](canvas/canvas-820-drawn.png) |
| 已折叠侧栏 | — | [跟随轨道](canvas/canvas-1298-primitives-collapsed-rail.png) | [跟随轨道](canvas/canvas-820-primitives-collapsed-rail.png) |

[CanvasKit 逐帧、焦点、降动和文档回执](canvas/canvas-menu-trace.json)。1298 宽时 Esc 到 Primitives 和眼睛按钮的时间分别约 174 ms 和 171 ms，窄窗约 169 ms 和 175 ms。实际耗时包含渲染调度，不等同于声明的 150 ms。[原生 Skia 画面](skia/)来自 widget host 的真实 paint/hit/key 测试，并非 macOS、Windows 应用截图。

## 复跑

从仓库根目录运行。用与 Cargo 锁文件匹配的 `wasm-bindgen`。脚本打开仓库验收稿的临时副本，使用独立 Managed loopback daemon 和 Chrome Profile，不访问现有浏览器会话。

~~~sh
r8_out="$(mktemp -d)"
cargo build --locked --offline -p op-host-web-server
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown \
  --no-default-features --features canvaskit --release
mkdir -p "$r8_out/pkg"
wasm-bindgen --target web --out-dir "$r8_out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r8_out/pkg/assets"
node tools/replay-editor-menus.mjs "$r8_out/canvas" "$r8_out/pkg"
OPENPENCIL_R8_SKIA_DIR="$r8_out/skia" cargo test --locked --offline \
  -p op-host-native --features gl-host --test editor_menus
cargo test --locked --offline -p op-editor-core -p op-editor-ui -p op-host-native -p op-host-web \
  --features op-host-native/gl-host,op-host-web/canvaskit
cargo check --locked --offline -p op-host-desktop
~~~

可用 `OPENPENCIL_CHROME_BIN` 指定浏览器。渲染器和基础时钟保持原样。实际回放包有 0 个 `env.*` 导入，未运行 `wasm-opt` 的 gzip 为 6,174,945 字节，低于 6 MiB。机器未安装 `wasm-opt`，未跑完整优化门禁。

当前合流版另验右键关闭后真实 Find 输入、Run Settings 关闭后向 Primitives 交接焦点，以及 Primitives 的语义打开文件动作。浏览器选取本次生成的 SVG，验证导入可编辑且可撤销。语义点击回放和原生宿主队列都不是系统读屏实测。
