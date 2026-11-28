# R66 · 点击 Slides 缩略图选择真实画板

从 R60 `336f11b4c` 起，只改普通主键点击。同一图卡按下、抬起并通过原有命中和拖排判断后，Web/Native 共用路径用现有 `set_single_selection` 选真实画板，再走原有取景。没改选区模型、历史、布局、缩略图绘制、演示时钟、相机算法或导出。因为选中后 Inspector 可见，原取景按可用画布算，尤其是窄窗，不再用未扣掉 Inspector 的空间给初次点击取景。

## 同稿、双宽、DPR 2

深色 1298 × 1029 和 820 × 900 CSS px。参考用 [公开匿名 Pen](https://app.pen.dev/) 的全新临时资料夹，在空稿出现后先断网，再通过可见工具和 Inspector 自建 A/C/B。产品只用 [仓内 east.op](../r48-deck-fallback/east.op) 的临时副本。尺寸 A 630 × 420、C 500 × 260、B 260 × 300。以下是**从已选 A 改点 C**后的实际画面。

| 路径 | 1298 × 1029 | 820 × 900 |
|---|---|---|
| 匿名 Pen | [宽](evidence/pen-wide-switch-c.png) | [窄](evidence/pen-narrow-switch-c.png) |
| R60 原 CanvasKit 只移动镜头，仍选 A | [宽](evidence/before-wide-switch-c.png) | [窄](evidence/before-narrow-switch-c.png) |
| R66 CanvasKit 取景并选 C | [宽](evidence/canvaskit-wide-switch-c.png) | [窄](evidence/canvaskit-narrow-switch-c.png) |
| R66 Native Skia 宿主取景并选 C | [宽](evidence/skia-wide-switch-c.png) | [窄](evidence/skia-narrow-switch-c.png) |

| 真实动作 | 匿名 Pen | R60 CanvasKit | R66 CanvasKit / Native Skia |
|---|---|---|---|
| 无选区时悬停/按住 A，然后抬手 | 抬手前无选区，抬手后 A，Inspector 是 A | 抬手后仍无选区 | 抬手才选 `r48-a`，Inspector 出现 |
| 重复点 A，或从 A 悬停/按住 C | 保持 A 及对应取景，参考按下就移动 DOM 焦点 | 重复点 A 仍无选区。经 Layers 选 A 后，悬停或按 C 仍保持 A | 保持 A 及取景，按住后移出边栏再抬手也不会选 C |
| 在 C 内完成点击 | 只选 C，Layers 也选 C，Inspector `70 / 995 / 0° / 500 / 260` | 镜头在 C，选区仍为 `r48-a` | 只选 `r48-c`，焦点报告为 C，Inspector 是真实 Frame。Web 可聚焦名字输入并用 Esc 退出编辑，Skia 读取真实 `NodeName` 焦点。点击不改文件或历史 |
| Tab、打开 PDF、Esc | C → Present → Export PDF。Esc 回 Export PDF，C 不变 | 同焦点路径，仍为 A | 同路径，Esc 前后选区 C 不变，镜头不动 |
| 真实选区 PDF 或 Present | PDF 为 C 单页 500 × 260，放映画面为 C | PDF 为 A 单页 630 × 420，虽刚取景到 C，放映仍为 A | Web 真实下载 C 单页 500 × 260。Native 文件意图及解析的选区都是 C。真实放映为 C，Esc 回到 C 和原取景 |
| 普通行焦点 Esc | 清选择，参考随 Inspector 关闭另做取景 | 清选择，产品原取景行为 | 清选择，不能再发选区 PDF。没有新加取景行为 |

Pen 在宽/窄从 100% 分别到 A 87%/12%、C 110%/15%，放映退出仍选 C，实测回到 113%/16%（首轮宽测 114%）。普通行 Esc 清选后为 156%/60%。OpenPencil 选 A 后 93%/17%、选 C 后 100%/22%。CanvasKit 走真实 Present 和 Esc 后，双宽的 zoom、可用区和画板颜色包络在本次采样一致。Native 明确断言准确 pan/zoom：C 宽 `(407.5, −584.5, 1.0)`、窄 `(418.74, 230.75, 0.218)`，进入放映前与退回后完全一致。未对参考取景数值、阶段焦点或 ESC 后折返做一比一声明。

原始输入、节点/焦点回执和截图可分开检查。

- **匿名 Pen** [宽原始 JSON.gz](evidence/pen-wide.json.gz) · [窄原始 JSON.gz](evidence/pen-narrow.json.gz) · [宽放映图](evidence/pen-wide-present.png) · [窄放映图](evidence/pen-narrow-present.png) · [选 C 的 PDF](evidence/pen-wide-selected.pdf)。公开 UI 只暴露这批合成稿的行名和 `aria-selected`，没有稳定文档节点 ID 可读。没有推断其内部 ID。
- **R60 基线** [宽原始 JSON.gz](evidence/before-wide.json.gz) · [窄原始 JSON.gz](evidence/before-narrow.json.gz) · [仍选 A 的 PDF](evidence/before-wide-selected.pdf)。从无选区点 A 后用真实 Layers 选 A，才提供和参考相同的既有选区，再点 C。
- **CanvasKit** [宽原始 JSON.gz](evidence/canvaskit-wide.json.gz) · [窄原始 JSON.gz](evidence/canvaskit-narrow.json.gz) · [宽放映](evidence/canvaskit-wide-present.png) / [宽返回](evidence/canvaskit-wide-return.png) · [窄放映](evidence/canvaskit-narrow-present.png) / [窄返回](evidence/canvaskit-narrow-return.png) · [宽选区 PDF](evidence/canvaskit-wide-selected.pdf) · [窄选区 PDF](evidence/canvaskit-narrow-selected.pdf)。
- **Native Skia** [宽选区、viewport、历史 JSON](evidence/skia-wide.json) · [窄选区、viewport、历史 JSON](evidence/skia-narrow.json) · [宽放映](evidence/skia-wide-present.png) · [窄放映](evidence/skia-narrow-present.png)。输入经过 `WidgetHostNative` 的正常 paint/hit/key 入口，放映中心是 C 的 `[112,169,248]`。不是桌面系统窗口、另存面板或读屏测试。

## 负控及范围

- Tab、hover、鼠标按下、长列表滚轮和拖动本身不选节点。Pen 十一张卡的 `scrollTop` 0 → 620，选 A 与镜头不变。本次参考 A→C 拖尝试未重排，只移动了焦点，不能据此推断 Pen 的可用重排/改宽方式。产品既有拖排成功从 A/C/B 变为 C/A/B，一次 Undo 复原，不移动画板或换选区，Skia `history` 0 → 1 → 0。CanvasKit 主机画布及行选择都保持 C。现有文件绑定 actor 的全量文档同步在拖排/Undo 后把 `/api/mcp/selection` 镜像清空，R60 基线也如此。原始记录同时保留镜像和 Web 真正活跃的行选择；未更改通用同步。[Web 宽滚动](evidence/canvaskit-wide-scroll.json.gz) · [Web 窄滚动](evidence/canvaskit-narrow-scroll.json.gz)
- Pen 从 PDF 方向用 Shift+Tab 回 C 后，ArrowUp 让文档改选 A，DOM 焦点仍在 C，接着 Enter/Space 没有再改。在产品保留 R60 的方向键移动行焦点和 Enter 的纯取景，不给键盘、辅助动作、触控或修饰键推定同一新行为。Native 实测 Shift 点 A 不换走 C。产品 Web 点击同一已聚焦行时实际 DOM 焦点也可能落到 body，保留现状，不能外推成参考逐步焦点一致。
- R60 原 Web 双宽含真实场景缩略图、全稿/选区 PDF、拖排、滚动条和固定底栏。Native `--lib slides` 包括原有双方向 resize gutter 与触控布局。[宽 R60 回执](evidence/r60-wide.json.gz) · [窄 R60 回执](evidence/r60-narrow.json.gz)
- R54 原无选区 `blank-split-certified` 双宽仍实际放映 B，保持原空画布构图语义，返回出现 C 的边缘，73%/40%，且移动编辑目标 `r48-b` 后一步 Undo。R43 Native 原两项检查通过，普通 Play 和边栏都仍优先显式选区，无显式选区沿用旧 fallback。R15 原路由 Play 三轮通过，按原 `compare.py` 从真实双画面到单画面 CanvasKit uniform 复算，A→B 首独立采样 800/816/800 ms，B→A 800/800/816 ms，都是原 800 ms 门限后的帧采样，不是用等待时间代替过渡。[宽 R54](evidence/r54-wide.json.gz) · [窄 R54](evidence/r54-narrow.json.gz) · [R15 数值](evidence/r15-transition.json) · [R15 三轮回执](evidence/r15-passed.json)

## 复跑

从仓库根运行，复用现有 Cargo target、daemon、CanvasKit、字体和 [R60 诊断脚本](../r60-slides-rail/README.md)。浏览器用新隔离配置，文件是一次性 loopback 副本。无需账户。`gzip -dc` 可查看归档 JSON。[实际构建哈希](evidence/build-hashes.json)

```bash
run="$(mktemp -d /tmp/op-r66.XXXXXX)"
r66=docs/testing/r66-slides-selection
r60=docs/testing/r60-slides-rail
node "$r66/pen-reference.mjs" "$run/pen-wide" wide
node "$r66/pen-reference.mjs" "$run/pen-narrow" narrow

CARGO_TARGET_DIR=target/r1-wasm cargo build --locked --offline --release \
  --target wasm32-unknown-unknown -p op-host-web --no-default-features --features canvaskit
wasm=target/r1-wasm/wasm32-unknown-unknown/release/op_host_web.wasm
mkdir -p "$run/stock/pkg"
wasm-bindgen --target web --out-dir "$run/stock/pkg" "$wasm"
bash tools/stage-web-assets.sh "$run/stock/pkg/assets"
# Use the existing R60 op-host-web-server via OPENPENCIL_REPLAY_DAEMON if staged.
cargo build --locked --offline -p op-host-web-server
node "$r66/replay.mjs" "$run/stock/pkg" "$run/product"
node "$r60/replay.mjs" "$run/stock/pkg" "$run/r60-web"
bash "$r60/stage.sh" "$run/diagnostic" "$wasm" "$run/stock/pkg/assets"
node "$r60/compat.mjs" "$run/diagnostic" "$run/compat"

cargo test --locked --offline -p op-editor-ui --lib slides_panel
cargo test --locked --offline -p op-host-native --features gl-host --lib slides
OPENPENCIL_R60_NATIVE_OUT="$run/skia" OPENPENCIL_R48_NATIVE_OUT="$run/native-return" \
  cargo test --locked --offline -p op-host-native --features gl-host \
  --test r60_slides_rail --test r48_deck_fallback --test r43_deck_launch -- --nocapture
```

基线用 `336f11b4c` 的现有 `pkg`，同一 daemon，与当前相同的资源。运行 `node "$r66/replay.mjs" /path/to/r60/pkg "$run/before" before`。报告对应 shared 68 项、Native 56 项和 8 项原生宿主集成断言。已确认常规桌面式按键/鼠标的两个浏览器视口和 Native Skia 宿主。不外推到物理触屏、屏幕阅读器、系统窗口、Pen 用户稿或账号功能。
