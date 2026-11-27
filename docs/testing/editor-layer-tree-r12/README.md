# R12 · 图层树多选与同父重排

基线为已合流 R6／R7／R8 的 `77ddb0ca7`。只覆盖 S03／ED-01 的多选和同父重排切片，从同一份[可编辑副稿](../fixtures/editor-layer-tree.op)的临时副本起步。副稿有两个顶层 Frame、三个子矩形及一页不参与操作的对照页。没有修改 R1/R4/R7/R8 的既有回执，没有推送或部署。

## 参考与实测边界

父工作区的 `ux-rebuild-prep/acceptance-matrix.md` 中，S03 原先只验证展开和单选。新增参考来自 `app.pen.dev/` 两个独立无登录临时环境。先确认匿名空编辑器，再断网创建测试图形。未打开用户原稿或登录，也未读取应用内部状态。两个环境都为 1298 × 1029 CSS px、DPR 2、深色。

- [真实 Shift／Cmd 输入和行状态](reference/pen-selection.json)显示，选 ID `6` 后 Shift 到 `4`，会追加 `6,5,4`；Shift 回中间行不会缩减。Cmd 选 `4` 只追加该项，后续 Shift 仍从原选起点延伸。跨展开行的 Shift 按可见顺序取区间，不只是同父叶层。
- [向上拖动、Undo 与循环拒绝](reference/pen-up-cycle.json)和[向下拖动、Undo](reference/pen-down.json)来自另一隔离 Orca 标签的真实鼠标。子行高度与间距都是 28 CSS px。拖动中 DOM 行位置、顺序保持稳定，候选处出现蓝色指示，`drop` 后才改序。拖父进入自身子层有 `dragend`、没有 `drop`，顺序不变。HTML DragEvent 的 `dropEffect` 不是对克隆或移动语义的判定，以释放后的实际树为准。
- [Shift 稳态](reference/pen-shift-last.png)、[向下拖动中](reference/pen-down-during.png)、[释放后](reference/pen-down-after.png)、[Undo 后](reference/pen-down-undo.png)、[循环拒绝中](reference/pen-cycle-during.png)。这些是浏览器内容帧，不包含系统拖动影像。事件时间戳是采样记录，没有推断 Pen 的激活阈值、缓动或延时。未测 Pen 窄窗、系统窗口、账号模式、合法跨容器搬运或多行一起拖。

## 同副稿对照

| 路径 | 集成基线 CanvasKit | R12 CanvasKit |
| --- | --- | --- |
| 展开 Stack A 后点 Amber、Shift 点 Violet | 只有 `leaf-a, leaf-c`，Inspector 显示 2 项，Mint 无蓝框 | `leaf-a, leaf-b, leaf-c`，Inspector 显示 3 项，三个实际选框都取到蓝线像素 |
| 追加和作用域 | Shift 是端点切换；Cmd 行点击替换选区 | Shift 追加展开行区间，Cmd/Ctrl 可做非连续追加或移除。折叠时不把隐藏的后代纳入区间。画布 Shift 仍是逐对象追加／切换，不套用图层行区间 |
| 将 Amber 向下拖到 Violet 行下沿 | 拖动时行重排，实际把 `leaf-a` 提到页根 | 原行不跳。指示与提交命中同一行边，`stack-a` 变成 `[leaf-b,leaf-c,leaf-a]`，页根仍为 `[stack-a,stack-b]` |
| 单次历史 | 画布仅选中已能点亮 Undo；把末尾层放回相邻同槽也会新增 Undo | 仅选中／框选、相邻原位、面板外释放或父级放入自己后代不增加 Undo；实际同父重排一次 Undo 恢复，下一个 Undo 禁用 |
| 保存与重开 | 现有文件路径作对照，不改文件逻辑 | 重新将 Violet 向上移到第一，真实 Save POST 200，磁盘与文件选择器重开均读到 `[leaf-c,leaf-a,leaf-b]`。副稿原属性及对照页无改动 |

独立 R12 截图在鼠标拖动中保留原行和原缩进，仍为 2 CSS px 插入线。合流追加了 Pen 参考中可见的目标父行描边与 1 CSS px 插入线，当前回放验证这两处，触屏专用握柄与原流程保留。单独验了有意把 `leaf-c` 放到空 `stack-b` 中间的现有 Into 路径，保留其局部 x/y，并且一次 Undo 还原两棵子树。本轮不是跨容器坐标转换、自动布局或多行拖动的验收。

### CanvasKit 与 Skia 证据

- [基线状态](baseline/receipts.ndjson)与[候选状态](canvas/receipts.ndjson)每行一个视口。含收到的真实节点 ID、活动页、DOM 树选区、Inspector、画布像素、父级顺序、可信输入、Undo 能力状态和保存重开回执。编辑器本地选区和 daemon 的选择同步分别记录，文档推送后的 daemon 投影可能清空，重开后通过实际重选回读，不把它当画布选区。
- 1298 × 1029：[基线范围漏选](baseline/1298-range.png) · [候选范围](canvas/1298-range.png) · [基线向下拖错作用域](baseline/1298-reorder-down-stable.png) · [候选导线](canvas/1298-reorder-down-during.png) · [候选释放](canvas/1298-reorder-down-stable.png) · [Undo](canvas/1298-undo.png) · [重开](canvas/1298-reopened.png)。
- 820 × 760：[基线范围漏选](baseline/820-range.png) · [候选单选](canvas/820-nested-single.png) · [候选范围](canvas/820-range.png) · [实际画布点选追加](canvas/820-canvas-add.png) · [框选稳态](canvas/820-marquee-stable.png) · [向下拖动导线](canvas/820-reorder-down-during.png) · [候选释放](canvas/820-reorder-down-stable.png) · [重开](canvas/820-reopened.png)。窄窗使用已有 Shift+1 在 Inspector 打开后适配相机，再按原姿势验证两栏不挡目标；选中时没加自动适配。框选起于空白，命中页根两个 Frame，未宣称进入容器后的嵌套框选。
- [Native 回执](skia/receipts.ndjson)来自真实 Rust widget host、AccessKit 树和 DPR 2 Skia raster。1298/820 两档为与 Web 一致的模拟视口；实测 Undo 栈长度 `0→1→0`，相邻放回和循环拒绝保留 redo，截图中的导线做了像素断言。不是系统窗口或读屏结果。
- **S06 关联项**验证了有实际命中、树右键 Esc 回同一眼睛、Esc 不改可见性、眼睛真实点击和 Undo 恢复，以及 R7 Find 取得自己的 IME、Esc 不回旧眼睛。全量 R7/R8 浏览器回放另验了弹层优先级、键鼠、焦点与缩放区域。本轮不改工具栏或菜单动效，也不扩展为 S06 的读屏、触摸或全套按住／反向变速测试。

两种宽度的 CanvasKit 都在目标边缘的 8 个横向取样点读到蓝色导线，基线在同样位置均为 0。窄窗复测时，绘图工具轨右缘 x=430，Inspector 左缘 x=591，三个实际子层点击点位于 x=465.5、488、511。两侧的区域及选框跟随仍使用集成布局。

## 复跑

已完成四个 Rust crate 的测试、双尺寸 CanvasKit、原生宿主和 R7/R8 回放。[测试回执摘要](regressions.txt)

仓库根目录执行。有效的 `wasm-bindgen` 必须与本机 Cargo 锁定版本相配，产品脚本是仓内 CDP 回放，需有 Chrome/Chromium（可设 `OPENPENCIL_CHROME_BIN`）。

~~~sh
r12="$(mktemp -d)"
cargo build --locked --offline -p op-host-web-server
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown \
  --no-default-features --features canvaskit --release
mkdir -p "$r12/pkg"
wasm-bindgen --target web --out-dir "$r12/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r12/pkg/assets"
node tools/replay-layer-tree.mjs "$r12/canvas" "$r12/pkg"
# 对按同样方法构建的 77ddb0ca7，可用 observe 输出旧行为，不把差距算成通过。
node tools/replay-layer-tree.mjs "$r12/baseline" /path/to/baseline/pkg observe
OPENPENCIL_R12_SKIA_DIR="$r12/skia" cargo test --locked --offline \
  -p op-host-native --features gl-host --test editor_layer_tree -- --nocapture
cargo test --locked --offline -p op-editor-core -p op-editor-ui -p op-host-native -p op-host-web \
  --features op-host-native/gl-host,op-host-web/canvaskit
python3 docs/testing/editor_navigation_replay.py \
  --daemon target/debug/op-host-web-server --bundle "$r12/pkg" --out "$r12/r7"
node tools/replay-editor-menus.mjs "$r12/r8" "$r12/pkg"
~~~

可选参考重采使用 `node tools/replay-layer-tree-pen.mjs "$r12/pen"`，仅打开匿名编辑器的根 URL，断网后才编辑独立空稿。复测 Pen 拖动可在同条件的 Orca 隔离标签用普通鼠标从末行拖到首行上缘、从首行拖到末行下缘并各执行一次 Undo。暂停释放可看指示，再尝试父层拖到其子行，观察是否实际产生 drop。

R8 回放明确区分实际 INPUT 和镜像 ID，用两者一起核对 R7 查找。这不是产品焦点路由改动。文件闭环用当前 File 镜像可见行定位真实鼠标操作，历史对照才回退旧坐标。

所有写操作只发生在自己的临时测试副本。R9 Browser、R10 Zoom/File、R11 渲染性能、时间轴、导出、既有门禁、Jian 与远端不在本轮改动内。
