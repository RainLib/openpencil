# R85 · Scale 数字编辑、九点锚与预设

Pen 同一个 Scale 会话里的 **2x 是替换倍率**。在中心先输入 `250%`，失焦后矩形由 100 × 60 变成 250 × 150。选左上，再点 `2x`，尺寸变成 200 × 120，保持当时的左上角。撤销一次回到 250 × 150，再撤销回到 100 × 60。显示坐标有最多 1 个稿件像素的取整差。

用 `K` 进入时选中 `1x`。点 Move Tools 菜单的 Scale 时则回焦到披露按钮，即使已选择对象，随后可以直接按 `V`。真实输入上的 `Enter` 应用并返回 Move，数字失焦或选预设则保留 Scale。第一个 `Esc` 丢弃输入，第二个退出工具。按 `Tab` 可从倍率转到预设，再按行经过九点锚。预设从 95% 大小淡入到实尺，主面板本身没有相同的转场。 [初次实测](../r82-scale-inspector/README.md)

OpenPencil 的数字面板与拖角共用布局解算和原子缩放，预设使用独立的短动画。文字录入和焦点归属复用两个宿主的 Inspector。在默认视口的普通矩形上，面板为 221 × 261 CSS px，W/H 行从 y200 开始，倍率和锚点从 y230 开始。

操作仍以 R82 已证明的变换范围为限。多选、旋转、带约束的布局、实例和复杂效果不在这次验收内，已支持的对象不会被降级为普通 Move 调尺寸。触摸界面及其他语言的实际界面截图也未由这组窄窗桌面回放覆盖。

## 复跑

公开 Pen 对照从匿名空稿开始，完成加载后断网，不读账户和既有设计。OpenPencil 回放用真实 Chrome 指针和键盘、独立 loopback daemon、同一可编辑 `.op` 和已构建的 CanvasKit 包。检查几何除了屏幕截图和控件位置，还会读取 daemon 实际文档中的尺寸、坐标、描边、圆角和撤销结果。

```sh
proof="$(mktemp -d)"
node docs/testing/r82-scale-inspector/pen-reference.mjs "$proof/pen-wide" wide --workflow
node docs/testing/r82-scale-inspector/pen-reference.mjs "$proof/pen-narrow" narrow --workflow
OPENPENCIL_REPLAY_DAEMON="$PWD/target/release/op-host-web-server" \
  node docs/testing/r85-scale-panel/replay.mjs "$PWD/target/web-package" "$proof/openpencil"
```

同一套固定测试构建也可复验 `selection_scale`（编辑内核）及 `scale_inspector`（Native 宿主），无需新建带任务号的 Cargo 输出目录。

## Web 实测

正式候选包在 1298 × 1029 与 820 × 900（DPR 2）两宽均通过。两组分别验证了百分比、数字倍率、W、H、键盘预设、失焦提交和会话内替换倍率，订正了 Web 弹层没有持续请求下一幀的问题。守住的是这些几何和交互，不是相同的文本或所有像素。顶端 Create Component 图标轮廓及焦点蓝色仍可分辨。

[Pen 两宽数据](evidence/pen-reference.json) · [Web 宽窗回执](evidence/openpencil-wide.json) · [Web 窄窗回执](evidence/openpencil-narrow.json) · [倍率框实拍](evidence/openpencil-center-wide.png) · [Pen 预设](evidence/pen-presets-narrow.png) · [OpenPencil 预设](evidence/openpencil-presets-narrow.png)
