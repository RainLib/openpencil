# R27 双页放映实测

匿名 Pen 现在能在自建的两页稿上完成放映。它的前后按钮和左右方向键在首末端**循环**：从末页继续向右回第一页，从第一页继续向左到末页。OpenPencil 在 `0e017bd29` 会停在边界并禁用相应按钮。这次只改了活跃 Deck 的显式翻页命令和两个放映按钮的启用规则。两张及以上循环，单张在 OpenPencil 仍无可用的相邻页。舞台轻点／横划和 Home/End 保留原语义，不改原型路由、Shader/SVG/遮罩时钟或共用 repaint 调度。

## 匿名 Pen 直接观察

Chrome 158.0.8127.37，macOS 26.7.3（25G342），1298×1029 CSS、DPR 2、浏览器缩放 100%、暗色、未模拟减少动效。先在独立新 profile 的匿名公开编辑器打开 `untitled.pen`，看到 `Sign In`，然后把这个 profile 的页面设为离线。用可信浏览器鼠标输入创建两张 640×420 的上下排列白板，各有 220×120 灰色可编辑矩形，A 在 (58,80)，B 在 (362,195)。没有打开、读取或写入用户文件，没有账户或付费工具。Pen 桌面文档描述 Slides、方向键、空格／Enter 和 Esc，能力说明不替代下面的浏览器实测。[匿名公开编辑器](https://app.pen.dev/) · [官方 Slides 说明](https://docs.pen.dev/core-concepts/presentations)

- 从 Slides 的 `Present` 实际进入。此样本虽有 Frame 1 的缩略项 `aria-selected`，进入录制的稳定页是 B。未据此推定所有入口的起始页规则。右方向键 B→A，左方向键 A→B。鼠标 Next 从 B→A 和 Previous 从 A→B 也成功，两个按钮仍启用。100% 下还能用左右键翻页，尺寸不复位。回到 Fit 后 Esc 将控制归还给 BODY，Slides 仍开，本次编辑选中 Frame 2，紧接 ArrowRight 将 X 从 −285 改为 −284，一次 Meta+Z 恢复 −285。
- 翻页捕获到同一白板框的 A/B 相邻状态，没有采样到两板混合、滑移或缩放的中间帧。一次 B→A 的相邻 screencast 帧间隔是约 16.67 ms；其它腿采样稀疏，不能证明所有未捕获区间无任何短变化。不将按钮的 150 ms CSS 样式过渡解释为幻灯片 easing，不以 CDP 回包或 headless 时间戳声称输入到屏幕延迟。
- Fit 白区 [40.5,115,1258,914] CSS，100% [329,304.5,969,724.5]。Pen 入场、出场和 Fit ⇄ 100% **另有镜头/比例变化**。例如 Fit→100 的缩小先出现约 1102、1010、935，再变为 663、647、640 CSS px，后段明显减速。最后一个可分辨的变化分别在两次缩放首次变化后约 317 和 383 ms，这是取样区间，不是厂商曲线或固定时长。官方更新记录也单列进入和退出演示的画布运动。[官方更新记录](https://www.pen.dev/changelog)
- Meta+Enter 重新进入和右上 `Stop Presenting` 返回也有实录。此匿名 Web 流中未确认普通 Space/Enter 总能翻页，故保留官方 Desktop 说明与实际观察的区别。右上控件此次在 DOM 非全屏时实际停止放映，不把 Pen 图标推断为 OS 全屏入口。未对 Pen 做线上保存或安装受限桌面版。

## OpenPencil 的修订边界

`PresentationHost` 仅在已有 Deck 播放时将显式键盘/按钮导航交给同一个循环规则。Slides 的板序、Fit/100 稳定矩形和原来的底部命中区域不变。不会写入文档或 Undo。两页默认切换仍是下一次真实绘制直接换板，不添加交叉淡化。Pen 的镜头缓动、返回时跟随当前幻灯的选区和右上返回样式仍有区别。本次不搬动 OpenPencil 的已验全屏入口，不改原选择/相机恢复策略，也不根据采样拟造一条 Pen 镜头曲线。R6 自建原型的 800 ms 是 authored 路由，此处不当成 Pen 幻灯片动画。

| 同一真实输入 | 公开 Pen | OpenPencil 基线 | OpenPencil 修订后 |
| --- | --- | --- | --- |
| A 上按左或点上一页 | B | 留在 A，上一页禁用 | B |
| B 上按右或点下一页 | A | 留在 B，下一页禁用 | A |
| 100% 下翻页 | 保持 640×420 | 保持 640×420 | 保持 640×420 |
| Fit 稳定白板 | 约 1217.5×799 CSS | 1218×799 CSS | 1218×799 CSS |

## 执行回执

- **CanvasKit Web。** `0e017bd29` 和 `479589310` 均编译真实 release Wasm，独立 profile、同一台 Chrome、同一可编辑稿。回放验证实鼠标上一页/下一页、方向键、100%/Fit、Esc、再次进入，实际放映不显示编辑器控件。从舞台退出回 BODY，原选区 `Rectangle A` 重新接收 ArrowRight，X 从 58 到 59，再以一次 Undo 恢复 58。画布像素中的矩形也确实移动了 2 个物理像素并回原位。另一次从 Tab 聚焦的 `Exit presentation` 按 Esc，焦点回到 `Canvas` 可访问节点。[Web A](evidence/web-a.png) · [Web B](evidence/web-b.png) · [返回编辑器](evidence/web-editor-returned.png)
- **实际保存与重开。** 新 daemon 挂载的初始同步在第一次 Play 之前将 wire version 0 变为 1，未改设计或文件。两个版本在各自放映及 Esc 后均仍为 1，有相同的文档与未写入的磁盘字节。真实 nudge/Undo 分别到 2/3。随后实际点击 File → Save，只有 scratch 副本更新 mtime，规范序列化仍保留两个文档页、两张放映板和相同可编辑内容。新 daemon 进程从该副本重开，实际再次播放完 A 和 B 并返回，文件 SHA 与 Save 后一致。仓内稿 SHA 一直为 `4695b3148106d53f97cd9002abc2b4bf2307e991b9801e4ccabd78ad0bdaf97e`。[保存回执](evidence/save-and-focus.json)
- **原生 Skia。** 通过 `WidgetHostNative` 真实 host 键路、底条按下/释放与 Skia raster，做同尺寸和 DPR 的 A/B Fit 与 100%、环回、Esc、恢复编辑视角/选区/Slides 以及 nudge 后 Undo。无手动拼合参考图片。测试初态用独立稿预置编辑态，保存实测属于上一条浏览器到本机 daemon，不声称 native 窗口经过 Save。[Skia A](evidence/skia-a.png) · [Skia B](evidence/skia-b.png)
- **OS。** macOS 会话仍锁屏，未验证物理键鼠、显示器实际输出或 OS 全屏；未运行 Windows 原生窗口。不要把 Chromium headless 或带 Skia 的宿主测试算成 OS 操作。公开 Pen 对照为匿名 Web，不是 Pen 桌面实测。[Pen A](evidence/pen-a.png) · [Pen B](evidence/pen-b.png)

Rust 五个相关库 5,872 通过、8 忽略、0 失败，另有 1 项同稿 Skia 和 1 项 Desktop 键路通过。R15 当前 Wasm 的 3 轮真实 A 重播、A→B、B 稳定、B→A、关闭通过，包括 authored 800 ms、状态/Shader/遮罩像素、尾段每个 rAF 至多一次提交、关闭后 0 次。R24 同 Wasm 的一轮原样玻璃拖动 120 个可信移动、实际终点、一次 Undo 和 0 idle 通过，只做行为回归，不新报性能。未改常规编辑/静态模式、Jian、R25/R28 或 R26/FX-06 门禁。未推送或部署。

两页内容和复跑脚本在本目录。原始浏览器事件、完整缩放和翻页的 screencast PNG、保存/重开、R15/R24 与宿主日志在本地归档，可重算。[复跑命令](README.md) · [本机原始证据](../../pen-dev-audit/r27-presentation/raw-evidence.tar.gz) · [像素轨迹](geometry.json)
