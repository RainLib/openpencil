# Pen Scale · 数字缩放与锚点的真实响应

**数字缩放和拖角是两条独立路径。** 这组对照只验 Pen 的数字面板，不代表 OpenPencil 已实现该面板。参考使用新匿名稿，加载完后断网，通过真实 R 拖绘一块 100 × 60 的普通矩形。没有使用账户、个人稿件、系统剪贴板或内部状态。

按 K 后，右侧正常属性区替换为 Scale 区，名称、Create Component 和 Context 仍在上方。W/H 同行，下一行左边是倍率和预设，右边是 3 × 3 锚点。默认倍率框得到焦点并选中 `1x`，默认锚点在中心。点击具体锚点后可真实输入数字或百分比。官方说明还包含变量、组件和 Fill 尺寸需要转为固定值的语义，本组未测试这些情形。 [Pen 绘图与缩放文档](https://docs.pen.dev/core-concepts/drawing-and-editing)

| 输入 | 锚点 | 实测 `ΔX, ΔY` | 实测宽高 |
| --- | --- | --- | --- |
| 倍率 `200%` | 中心 | −50, −30 | 200 × 120 |
| 倍率 `2` | 左上 | 0, 0 | 200 × 120 |
| W 输入 `150` | 右下 | −50, −30 | 150 × 90 |

两宽共六项一致。每次 Enter 都实际应用比例、返回 Move，一次 Undo 恢复原始坐标和尺寸。该矩形样本满足 `X' = X − (W' − W) × ax`、`Y' = Y − (H' − H) × ay`，其中锚点分量为 0、0.5 或 1。不要把这一组证据外推到旋转、多选、文本、变量、组件或拖动取消。

| CSS px | 1298 × 1029 | 820 × 900 |
| --- | --- | --- |
| W、H 行 y、高 | 200, 24 | 200, 24 |
| 倍率实际输入 | (1085, 230, 78, 24) | (607, 230, 78, 24) |
| 首／尾锚点 | (1190, 230, 26, 20)／(1250, 278, 26, 20) | (712, 230, 26, 20)／(772, 278, 26, 20) |

[宽窗 Move](evidence/wide-move.png) · [宽窗 Scale](evidence/wide-scale-center.png) · [窄窗 Move](evidence/narrow-move.png) · [窄窗 Scale](evidence/narrow-scale-center.png) · [逐案尺寸、焦点与矩形](evidence/measurements.json)

用真实按键和逐 rAF DOM 采样看切换。宽窗按 K 后第一个采样已经是 261 px 高的 Scale 面板，窄窗先用 840 px 旧外壳，第二帧到 261 px。两宽按 Enter 后，首个采样都恢复原面板高度。所采面板的有效透明度一直为 1，没有看到需要复刻的连续淡入或高度缓动。这个结论只覆盖这两个尺寸和这一条数字编辑路径。 [逐帧量测](evidence/panel-motion.json)

复跑只需 Chrome 和 Node，不需要构建 Rust。

```sh
proof="$(mktemp -d)"
node docs/testing/r82-scale-inspector/pen-reference.mjs "$proof/wide" wide
node docs/testing/r82-scale-inspector/pen-reference.mjs "$proof/narrow" narrow
```

加 `--motion` 可同时输出进出 Scale 面板的逐帧回执。
