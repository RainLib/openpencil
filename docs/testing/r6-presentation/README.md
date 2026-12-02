# R6 放映与可点击原型

本文保留 R6 的历史验收。后续 R27 对照了匿名 Pen 两页放映，OpenPencil 的显式前后按钮和翻页键现可首尾循环，舞台轻点和滑动仍保留原来的边界。 [R27 对照](../r27-presentation/report.md)

## 对照范围

父工作树 `docs/pen-dev-audit/ux-rebuild-prep/acceptance-matrix.md` 的 P01、P02 和 `shared-view-contract.md` 的 PresentationShell 是本次依据。Pen 只观察到 1298 × 1029 CSS px、DPR 2 暗色下的单页放映。对照 `traces/present-enter.json`、`traces/present-escape.json` 及两个 `*-after.png`，Play 点击后 640 × 420 的白色 Frame 居中显示，完整白像素范围约为 x 40–1258、y 115–914（末端不含）。右上全屏和右下缩放／前一页／后一页使用 28 px 区域，距边 12 px，底部按钮间隔 4 px。退出回到同文档 Slides 视图，键盘回编辑器。进出没有观察到壳或整幅舞台位移。退出轨迹中编辑器恢复时的局部图片 opacity 不是页间动画。

本实现基于这一个宽屏样本使用 40 px Fit 安全边，短边小于 400 px 时压到短边的 10%。舞台占据整个视口，不给编辑器顶部或左右预留条带。点缩放在 Fit 和 100% authored size 之间切换，也可用 `0` 和 `1`。导航支持方向键、Page Up／Down、Home／End 和前后按钮，轻点舞台前进，触控保持已有横划。前后页到端点后不绕回。左上显式退出是 OpenPencil 的鼠标／触控补充，不是 Pen 样本中观测到的按钮。全屏调用宿主接口，离开放映时归还此次放映进入的全屏。

P02 的真实两页放映、窄屏布局、缩放细节、全屏行为和快捷键是 **OpenPencil 的实测**，不代表 Pen 对这些操作的实现。P03 官方故事只有起始画面和公开档案终帧，不能据此验收连续轨迹、节点动效或 Inspector 操作。本次没有打开用户的 Pen 文档，也没有用参考截图做渲染输入。

## 样稿

- [editor-ux-pair.op](../fixtures/editor-ux-pair.op) 的副本含两个文档页，第一页含两张独立的 640 × 420 幻灯片。用“Empty canvas”往返检验文档页，另用 Play 中的导航检验滑页，两者不能互相替代。
- [routed_shader_clock.op](../../../crates/op-preview-core/tests/fixtures/motion/routed_shader_clock.op) 的副本含中文、可编辑的 [SVG 路径源](../../../crates/op-preview-core/tests/fixtures/motion/routed_shader_clock.svg)、alpha mask、SkSL Fill、两个合成路由和 `$state.remembered`。用画面中真正的“前往 B”和“返回 A”按钮导航，不用宿主的屏幕切换器代替。

两个样稿都是仓内可编辑内容。浏览器使用测试自己的文件副本。可点击原型与放映共用 Play 外壳。原型保留设备／屏幕切换器与原有设备框进出，800 ms 页面交叉淡化是样稿自己的路由配置，不是壳的动画。摄像机与指针状态留在 Play，编辑器继续持有自己的选区、页签和视角。

## 复跑

```sh
proof="$(mktemp -d /tmp/openpencil-r6.XXXXXX)"
docs/testing/r6-presentation/stage.sh "$proof/site"

# 在另一终端运行，只监听本机
python3 -m http.server 18976 --bind 127.0.0.1 --directory "$proof/site"

# 在原终端运行
python3 docs/testing/r6-presentation/replay.py http://127.0.0.1:18976 "$proof/browser"
```

`stage.sh` 构建当前 Rust Web wasm、生成 JS 绑定并复制仓内 CanvasKit 和运行资产。`replay.py` 用 Orca 创建自己的浏览器页，记录实际鼠标、键盘、fullscreenchange 和截图，然后关闭这些页。探针读取 CanvasKit 的 RGBA，时钟由复用的测试夹具驱动，因此可以按 0/400/600 ms 复取。文件载入使用浏览器 File drop 接口。除装载 fixture 外，播放、退出、缩放、两页放映、开关和导航均用 trusted 事件。测试页限制连接到同源。

P02 另有真实文件绑定流。仅传入可写的样稿副本。首次在第二个终端运行 `serve-bound.sh`。保存以后停止该进程，再以同一路径重启，然后执行最后一条命令。

```sh
mkdir -p "$proof/bound"
cp docs/testing/fixtures/editor-ux-pair.op "$proof/bound/deck.op"
docs/testing/r6-presentation/serve-bound.sh "$proof/site" "$proof/bound/deck.op" 18977

python3 docs/testing/r6-presentation/bound_deck.py http://127.0.0.1:18977 "$proof/bound/deck.op" "$proof/bound/fresh"
# 从同一文件重启 daemon 后
python3 docs/testing/r6-presentation/bound_deck.py http://127.0.0.1:18977 "$proof/bound/deck.op" "$proof/bound/reopened" --reopened
```

绑定流仅用 HTTP GET 观察版本、文档和页索引。Play 和实际保存来自 UI。它验证两次切换文档页、两次播放两张幻灯片和 Esc，Play 前后 daemon 文档和文件字节不变，最后明确通过 File → Save 持久化第二个文档页。重开后检查页索引与场景 metadata，并切回第一页重新放映。普通非 deck 路径另由 prototype 和宿主回归覆盖。

## 验收门禁

```sh
cargo test --locked --offline -p op-editor-ui -p op-host-native -p op-host-web -p op-preview-core --features op-host-native/gl-host,op-host-web/canvaskit --lib
cargo test --locked --offline -p op-host-desktop
cargo test --locked --offline -p op-engine-ffi --features editor --lib editor_pointer_release
cargo test --locked --offline -p op-render-export --test routed_shader_clock
cargo check --locked --offline --target wasm32-unknown-unknown -p op-host-web --no-default-features --features web
bash tools/check-widget-boundary.sh
bash tools/check-file-line-cap.sh
python3 tools/check-duplication.py
```

Native 回归使用真实 Skia raster surface 检查暗舞台、宽／窄页像素、独立摄像机、退出后原选区可 nudge/undo、应用状态、动画与遮罩。宿主和桌面 runner 的测试不等同于实机 winit 窗口、系统键鼠或系统原生全屏测试。浏览器的 DOM Fullscreen 有真实事件和界面回归，不据此推断 Windows、macOS 原生窗口或 Pen 全屏。普通 SVG 和既有 Shader 的对照使用原有的 routed fixture 回归。本次不改 Renderer、Jian、R3/R4/R5 或 FX-06 MP4 像素门禁。

工作台合流另用 [R1 回放](../editor-workspace-r1/README.md)。窄窗退出 Play 会恢复原编辑缩放，导入的 SVG 在原缩放可能很小。回放先确认选中真实可编辑图层，再通过 Shift+2 缩放到选区检查着色，然后用 UI 保存和重开。完整桌面测试命令同时构建 ACP 回归用的 example。
