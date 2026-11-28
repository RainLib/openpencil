# R82–R84 · Scale、左导航与 Inspector 合流验收

**同一个正式 Web 包通过了三个切片的双宽实测。** 两种视口为 1298 × 1029、820 × 900，DPR 2。Pen 对照使用匿名新稿，OpenPencil 使用隔离 daemon 和可编辑合成稿。通过的是下面列出的范围，不是整页或所有设计能力的 1:1。

| 切片 | 修改前／参考 | OpenPencil 正式包实测 |
| --- | --- | --- |
| R82 Scale K | 同样拖普通矩形右下角，Pen 的 Move 改尺寸但描边仍 8，Scale 将形状和描边按比例一起改。旧 OpenPencil 只有 Move。 | 120 × 80 样本同样拖动，Move 得 180 × 90／描边 8，Scale 得 180 × 120／描边 12，圆角 10 → 15。固定自由布局 Frame 200 × 150 → 300 × 225，子矩形和文字一起缩，字号 16 → 24。双宽真实菜单焦点、K/V、预览取消、一条 Undo、保存与重开通过。 |
| R83 左导航 | 两页样稿的首条图层从 y234 开始，Pen 为 y149。Layers 和 Slides 切换时原标签位置也会动。 | 双宽首条图层均为 y149，Layers／Slides 共享固定的 29 px 目标。间隙和空白位置不清选，键盘切换、真实切页、新增页 Undo、Sidebar 开关和 Present/Esc 往返通过。 |
| R84 Inspector | Vertical Frame 的 Flex 区块重复，Appearance 在 y777，Pen 为 y651。 | 双宽 Appearance y651、Fill y749。Alignment、Gap、Padding 共用一个 Layout。真实 Tab、IME 锚点、Width 编辑、Undo、Code 和 1092 × 818 的 2× PNG 导出通过。Tab 路过未改动的默认 Padding 不会写入四个零。 |

[Move／Scale 实拍](evidence/move-vs-scale.png) · [保存并验证重开的样稿](evidence/scaled-sample.op) · [宽窗 Layers](evidence/layers-wide.png) · [窄窗 Layers](evidence/layers-narrow.png) · [窄窗 Slides](evidence/slides-narrow.png) · [窄窗 Inspector](evidence/inspector-narrow.png)

## 验证与边界

- Scale 实际按下手柄时画布先变，daemon 文档仍是原稿。Esc 后像素回到原状、Undo 保持空，提交才产生一次历史编辑。原 Move 调尺寸、文字输入占有 K/V 和滚轮缩放也重复通过。 [原始对照与复跑](../r82-scale-tool/README.md)
- 左栏点击穿透在合流中修复，真实整数浏览器坐标 x284 位于 1 px 标签间隙，保留当前图层和文档选区。标签之外的视觉空位没有伪 Components／Libraries。右栏布局改动只针对普通选区的激活 Frame，R75 开 Path 两组归档尺寸的语义行边界不变。 [左栏](../r83-left-navigation/README.md) · [右栏](../r84-inspector/README.md)
- R79 四组顶栏与 R80 双宽工具轨复跑通过。顶栏外观回归保留右侧控件原像素，允许 R83 新描边在侧栏边界的实测半像素抗锯齿。R15 原 Shader／SVG／蒙版稿三次真实 A→B→A，首个独立 B 为 801–817 ms，关闭后全部零提交。 [量测和正式包](evidence/verification.json) · [稿内转场逐案回执](evidence/r15.json)
- 同一源码通过 Rust 核心 Scale 2 项、侧栏动效 1 项、共用导航 4 项、图层栏 56 项、属性栏 276 项及 Scale 相关共用 12 项。原生宿主通过 Scale 指针手势及属性栏 27 项，不等同于 macOS 系统窗口全页验收。 [各测试组回执](evidence/verification.json)
- Scale 仍不支持多选、旋转、Flex、实例、路径和效果的完整变换。目前是有明确范围的矩形、固定自由布局 Frame 及支持的子层、普通文本。Pen 的倍率、W/H 与九点锚面板已单独测量，尚未实现；左栏的组件／库、浅色细节与右栏 Code 密度也没有完成。 [数字 Scale 和切换逐帧参考](../r82-scale-inspector/README.md)

正式包源于 `8ee5a3196`。只在根工作树 `target/` 构建，浏览器回放共用一个 `target/web-package/op_host_web_bg.wasm` 和固定的 `target/release/op-host-web-server`。Wasm gzip **6,270,232 B**，比原上限少 **21,224 B**，无 `env` 导入，15 套目录均验到 2292 个键。 [包指纹和实际操作回执](evidence/verification.json)
