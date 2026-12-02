# R89–R91 · 本地预览合流

4310 使用同一正式 Web 包。替换后用新 Chrome 进程验证重新下载 Wasm，并实绘 2596 × 2058 画布。预览样稿的 SHA-256 未变。可用复杂 Scale 样稿在编辑器里另行打开体验。 [本地运行回执](preview.json) · [复杂 Scale 样稿](../r89-scale-complex/fixture.op)

| 切片 | 同包验收 | 未宣称对齐的部分 |
| --- | --- | --- |
| 复杂 Scale | 1298 × 1029 和 820 × 900，DPR 2。旋转输入 `116.6 × 101.96`，按住与释放读数相同。联合选框、共享锚、描边、一次 Undo、Esc 取消、HTTP 200 保存加真实文件选择器重开全部通过。 | 旋转父层、翻转、Auto Layout、路径、组件实例，普通 Move 的 X/Y 和角度约定，及细微视觉差。 [参考与双宽回执](../r89-scale-complex/README.md) |
| Slides 拖排 | 宽窄 × 正常／低动效四组。拖中只投影新顺序，真实放置才提交，4 × 4 个取消场景保留选区和原稿。 | 同一匿名 Pen 对四种起点都不重排。这一项是 OpenPencil 既有能力的修正，不是已对齐的 Pen 拖排。 [像素及原稿状态](../r90-slides-reorder/README.md) |
| Goodies Shader | 常规和低动效都可直接点击图块应用。悬停只改变当前图块，离开后无像素变化。新增层、原填充、调参、Undo 与键盘入口均用真实文档验证。 | Pen 可在无选区时插入示例，并按媒体播放公开图库。OpenPencil 仍是按需 SkSL 和本地预设目录。 [实测与复跑](../goodies-shader-tiles-r91.md) |

R82 双宽真实拖动、保存和重开通过，R85 双宽各 7 组数字交互也通过。R87 复验四组变倍换板，Fit 与 100% 的新板首帧均通过严格端点门槛。R15 实际 Shader／SVG A→B→A 三次，B 第一次独立绘制的 Shader 时钟均为 800 ms，未出现同一 rAF 重复提交或离场后空闲提交。 [放映宽窗](presentation-wide.json) · [放映窄窗](presentation-narrow.json) · [原型帧提交](r15.json)

正式包构建自 `ef749413e`。SHA-256 为 `ac90859aa17d9faa07ff3e18648f5cfc6e8aeb9f32b826e8f4aa49c18ffe6271`，Gzip 6,288,284 B，低于 6 MiB 门槛 3,172 B。无 `env` 导入，15 套语言各 2,293 键。始终用根仓库同一个 `target`，两条 Orca 子工作树不构建 Rust。暂存包已清理，服务仅保留 `target/web-package`。

Rust release 聚焦测试已过。Scale 过滤组为内核 10、共用 UI 12、Native 9，Goodies 共用 UI 8，Slides 内核 8、共用 UI 72、Native 21，以及板序共用 UI 8。Native R60 集成测试 11 项也通过，包括双宽 Skia 确实绘图、重排、Undo、PDF 目标及键路。复验让旧测试检查实际 43 px 工作台栏和首帧启动的取景动画，没有为旧测试改动产品行为。Native 的宿主与 Skia 测试不代表 macOS 系统窗口或物理触控验收。

## 下一组实拍差异

同样的多选 Scale 状态下，Pen 真图未呈现左上方对齐工具条，OpenPencil 仍呈现。参考画布为纯底，OpenPencil 的未设置页面背景显示点阵。底部输入条的连续纯色内区在两种宽度都比 Pen 向左 116 CSS px，窄窗还向上 36.5 CSS px。观察与 Pen 按整窗居中、OpenPencil 按画布带居中的推测一致，尚待切换 Inspector 和侧栏验证。R92、R93 先并行处理工具条和画布表面，底部位置保留为单独一项。此处不把品牌差异、匿名／工作区状态和按钮功能混作同一个像素误差。
