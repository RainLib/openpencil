# R4 · Run Settings

本轮从 `56758c7b8` 重做 Run Settings，没有改 R1 工作区几何或[上一段回执](../editor-workspace-r1/README.md)。Pen 对照取自父工作区 `docs/pen-dev-audit/ux-rebuild-prep` 的 R01、R02、motion-map 和匿名编辑器归档。这里保留[同视口原图](reference/)和[逐帧摘录](reference/pen-run-motion.json)，摘录保留了各原始 JSON 的 SHA-256。没有读取用户的 Pen 原稿。

## 对照和验收范围

以下均为 CSS px，顺序为 `x, y, width, height`。产品截图是 CanvasKit 在 DPR 2 的真实 framebuffer，Pen 归档 PNG 以 CSS 尺寸导出，不能直接逐像素相减。

| 视口 | Run Settings trigger | 默认父层 | Off 子层 |
| --- | --- | --- | --- |
| Pen，1298 × 1029，深色 | (296, 988.5, 27, 24) | (296, 756.5, 340, 228.25) | (559, 725.5, 63.05, 176) |
| OpenPencil CanvasKit，1298 × 1029，深色 | (296, 988.5, 27, 24) | (296, 756.5, 340, 228.25) | (559, 725.5, 63.05, 176) |
| OpenPencil CanvasKit，820 × 760，深色 | (296, 719.5, 27, 24) | (296, 487.5, 340, 228.25) | (559, 456.5, 63.05, 176) |

- **R01** — trigger 27 × 24、圆角 8，没有动效。默认弹层随实际 Composer trigger 定位，卡面圆角 14，深色底为 `#27272a`。人数、策略与串行区分开。人数支持键鼠选择，按策略保留原有 1–6 个工作进程或 2–4 个整稿方案的业务约束。整稿区按真实方案数扩展，独立渲染每个方案的模型和 Reset。
- **R02** — Off 子层和父层独立使用 150 ms `cubic-bezier(0.4,0,0.2,1)`，opacity 和 scale 同步从 `0/.95` 到 `1/1`，关闭反向。共享 Rust 布局把同一变换交给 paint、hit test 和可访问区域。第一下 Esc 只关闭子层，父层坐标逐帧不动，焦点回到 combobox；第二下 Esc 完成退场后回到实际的 Composer IME。reduced motion 无中间缩放帧，保持相同的焦点顺序。
- **真实模型设置** — 同一可用目录和现有授权，禁用不具备有效路由的条目。B 方案通过搜索和方向键选中 Ember，关闭重开后保留 B 的选择、人数 3 和整稿策略。Reset 让 B 重新跟随主模型，不更改人数、策略或文档。Web 回放只为 catalog GET 提供受控样稿，实际 UI 和设置状态走产品代码，共 0 次推理 POST。服务端和 Desktop 的现有循环用两套本机 HTTP 提供商另验实际分流、Stop 和产物保留。

通过的是 R01/R02 已测到的锚点、交互顺序及双层动效，不是全窗逐像素一比一。OpenPencil 使用仓库双页验收稿、不同相机和 R1 自己的工作区。键盘焦点在 OpenPencil 中保留显式视觉反馈。原型未确认的细节不由画面推断。独立的串行探索没有接入调度，清楚显示不可用，1–5 和三个维度不能提交；Off 子层只用于实做其可观察的打开、关闭与焦点行为。没有 820 宽的 Pen 归档、Pen 登录后真实模型或串行执行的取证，也没有验证付费、Hosted 帐号或 macOS/Windows 真窗口。

## 画面和逐帧回执

| 状态 | Pen 1298 × 1029 | CanvasKit 1298 × 1029 | CanvasKit 820 × 760 |
| --- | --- | --- | --- |
| 弹层前 | — | [关闭](canvas/canvas-1298-closed.png) | [关闭](canvas/canvas-820-closed.png) |
| Run Settings | [父层](reference/run-settings-open-after.png) | [父层](canvas/canvas-1298-open.png) | [父层](canvas/canvas-820-open.png) |
| Off 子层 | [两层](reference/run-variations-menu-open-after.png) | [两层](canvas/canvas-1298-child.png) | [两层](canvas/canvas-820-child.png) |
| 首次 Esc | [返回 combobox](reference/run-first-escape-after.png) | [返回 combobox](canvas/canvas-1298-first-escape.png) | [返回 combobox](canvas/canvas-820-first-escape.png) |
| 再次 Esc | [返回输入](reference/run-second-escape-after.png) | [真实 IME 接受草稿](canvas/canvas-1298-second-escape.png) | [真实 IME 接受草稿](canvas/canvas-820-second-escape.png) |
| 可用模型搜索 | 未对照登录态 | [筛选和选择](canvas/canvas-1298-model-search.png) | [筛选和选择](canvas/canvas-820-model-search.png) |
| 设置关闭后重开 | 未对照登录态 | [保留模型选择](canvas/canvas-1298-saved-settings.png) | [保留模型选择](canvas/canvas-820-saved-settings.png) |

[CanvasKit 逐帧和设置回执](canvas/canvas-trace.json)包含每个浏览器 rAF 的根、子层、trigger、Composer、Inspector 的投影矩形和真实 DOM 焦点。1298 宽的回放保留了已选矩形和 Inspector。常规焦点路径为人数 → Off → 串行 combobox → `op-ime-input`，键入草稿后通过实际编辑器绘制。两种宽度的首次 Esc 到 combobox 分别约 171 ms 和 167 ms，再次 Esc 到 IME 分别约 168 ms 和 170 ms，降动后约 32 ms。时间以输入事件为参考，包含画面调度延迟，不等同于定义的 150 ms。模型另有独立搜索 IME、候选项和 B combobox 的路径。CanvasKit 轨迹量的是投影尺寸与焦点，不把几何推算当成光栅 alpha 测量。

原生用实际 Skia raster surface 上的共享 widget host，不是 OS 实机截图。保留两组[原生画面](skia/)，并在测试时采样真实 RGB 混合验证 75 ms 中间帧 opacity 约 .776，且模拟真实 press/release、键路、IME commit 和 reduced motion。Skia 光栅目录不证明窗口装饰、系统输入法面板或读屏器的行为。

[Web Local](route/web-local.op)、[Web Managed](route/web-managed.op) 和 [Desktop Stop 后](route/desktop-after-stop.op)都是模型传输回归真实生成的可编辑产物。Local 用 Azure/Ember 在不同方案落地，Managed 反转顺序再验。Web Stop 只停止目标方向，兄弟方向继续并保留早先结果，测试结束仍有 3 个顶层节点。Desktop 同样保留原结果，并验证文档 Undo/Redo 不撤销每方案的模型设置。三份产物的模型响应均来自临时回环脚本。

## 复跑

从仓库根目录运行，使用锁定的 Rust、CanvasKit 和与锁文件匹配的 `wasm-bindgen`。脚本使用当前工作树的验收稿副本、独立 Managed loopback daemon 和临时 Chrome Profile，不用现有浏览器会话。不写验收稿原件，不登录，不发推理请求。

```sh
r4_out="$(mktemp -d)"
cargo build --locked --offline -p op-host-web-server
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown \
  --no-default-features --features canvaskit --release
mkdir -p "$r4_out/pkg"
wasm-bindgen --target web --out-dir "$r4_out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r4_out/pkg/assets"
node tools/replay-run-settings.mjs "$r4_out/canvas" "$r4_out/pkg"
```

需要时用 `OPENPENCIL_CHROME_BIN` 指定 Chrome。脚本在当前两个视口检查真实键鼠、模型禁用和 Reset、两层出场、真实焦点与 reduced motion。下面是共享宿主和路由回归，路由测试的证据与 UI 回放分开。

```sh
OPENPENCIL_R4_SKIA_DIR="$r4_out/skia" cargo test --locked --offline \
  -p op-host-native --features gl-host --test run_settings
cargo test --locked --offline -p op-editor-core -p op-editor-ui -p op-host-native \
  --features op-host-native/gl-host
cargo test --locked --offline -p op-host-web -p op-i18n --features op-host-web/canvaskit
export OP_VARIANT_MODEL_EVIDENCE_DIR="$r4_out/route"
cargo test --locked --offline -p op-host-services --lib variant_model_tests -- --nocapture
cargo test --locked --offline -p op-host-services --lib stream_member_stop_requires
cargo test --locked --offline -p op-host-desktop --bin openpencil-desktop launch_variants::tests -- --nocapture
cargo test --locked --offline -p op-orchestrator --lib variants_run::tests
```

Core、UI、Native、Web 和 i18n 回归通过。CanvasKit bridge 的比例测试、widget 边界、重复代码与 800 行检查通过。本机未安装 `wasm-opt`，完整的优化打包门禁未运行。通过 `wasm-bindgen` 的实际回放包有 0 个 `env.*` 导入，未优化 gzip 大小为 6,149,505 字节，低于 6 MiB 门限。
