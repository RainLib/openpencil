# R95–R96 · Move Inspector 与像素网格合流

本地 4310 与测试用同一 Web 包。候选从 `94cb3ad22` 构建，压缩后 6,241,293 B，低于原 6 MiB 门槛 50,163 B。没有 `env` 导入，15 种语言各有 2,294 键。仍用同一个 Rust `target` 和固定的 `target/web-package`。原预览稿的哈希未变，Chrome 冷开重新下载实际 Wasm 并画出编辑器。 [运行回执](preview.json)

| 切片 | 这次实测通过 | 仍未同版 |
| --- | --- | --- |
| Move Inspector | 两个宽度各 124 个可信事件。选两个矩形、加椭圆或固定尺寸文字，旧悬浮条区域都是 0 差异像素，六个按钮可点，可 Tab／Shift+Tab 和 Enter，单次 Undo 恢复。验证两个分布和四项布尔入口，点击 Union 并撤销。 | 自动尺寸文字、旋转、深层和锁定仍用经过验证的既有入口。整体 Inspector 的字段和光学没有宣称完全匹配。 [实测与复跑](../r95-move-alignment/README.md) |
| 像素网格 | 800% 下周期 8 CSS px，DPR 2 为 16 物理像素。实际平移 `+19,+11` 与网格精确同步。Tab／Space 关闭，刷新仍关闭，Tab／Enter 可重新启用，未改稿。 | 现用 Difference 混合，Pen 按底层亮度选黑白。OpenPencil 仍上限 800%，Pen 已实测 3200%。系统屏幕阅读器与物理触控待实机验证。 [像素与按键回执](grid.json) · [参考及实现说明](../r96-pixel-grid/README.md) |

R94 双宽输入条和 R93 暗浅 25 帧也在这个最终包通过。R95 将 R92 的 Move 浮动条替换为合格选区的 Inspector 入口。R92 原复跑是前一版历史验收，当前以 R95 对 Move 和 Scale 的覆盖为准。

同一包三次回归运行 Shader／SVG 原型 A→B→A。B 首个独立提交的 Shader 时间仍是 800 ms，同一浏览器 rAF 没有重复提交，关闭后空闲没有提交。 [原型采样回执](r15.json)

固定 Rust 目标的聚焦测试通过共用 UI 278 项、Native 宿主 58 项、Skia 实绘 2 项和原生设置 1 项。覆盖了多选焦点、Path 兼容、输入条和覆盖分流、绘制开关、真实 Skia 网格像素、专业触控绘制边带与旧设置迁移。Native 测试不等于已比对 macOS 窗口或真机触控。
