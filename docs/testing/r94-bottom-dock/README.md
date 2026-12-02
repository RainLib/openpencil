# R94 · 专业画布的浮动输入条

在两套一次性 Chrome 配置中，用同一匿名 Pen Web 版本 `page-de931e5f62c3b46b.js` 实际画一个矩形，切普通 Move、收起和打开 Inspector、按 K、开关 Sidebar，并输入和保留四行本地草稿。加载后断开参考页网络，不登录、不发送。OpenPencil 使用独立的临时文档和端口，所有输入是 Chrome 的真实指针、键盘及输入法事件。尺寸为 CSS 像素，截图 DPR 为 2。 [Pen Web 编辑器](https://app.pen.dev/)

| 场景 | 1298 × 1029，旧版 → 复跑版 | 820 × 900，旧版 → 复跑版 |
| --- | --- | --- |
| Move，有完整 Inspector | `[214.5,973,640,44]` → `[215,973,639,44]` | `[8,808,575,44]` → `[20,844,551,44]` |
| Scale，有短 Inspector | `[214.5,973,640,44]` → `[329.5,973,639,44]` | `[8,808,575,44]` → `[90.5,844,639,44]` |
| Scale，点击聚焦 | 高 `154` → `44` | 高 `154` → `44` |
| Scale，输入 2／3／4 行 | 高 `154/154/154` → `95.5/115/134.5` | 高 `154/154/154` → `95.5/115/134.5` |
| Scale，打开 Sidebar | `[8,930,378,91]` 保持 | `[8,801,378,91]` 保持 |

这些输入条外框与参考页一致。参考页同样在收起 Inspector 后回到整窗中央。把宽窗高度拉到 1360，普通 Inspector 仍保留右侧 229 px，不按它实际内容高度左右抖动。暗色浮动卡片内部 `#27272A`，底边距 12 px。没有用边栏位移重新定位原稿或镜头。

- 820 窗宽下，输入条盖住底栏部分缩放按钮。旧版为避开它们把整条抬高。现在由输入条占据重叠位置。实点底层百分比按钮被覆盖的位置，结果是草稿输入聚焦而不是打开 Zoom。Scale 中露出的 `+` 仍实际放大，键盘和无障碍缩放入口继续可用。
- 实际 Shift+Enter 保持原草稿并换行。浏览器文本输入带换行的内容也保留原行，失焦不清空。Run Settings 在单行和多行用同一按钮坐标，并可打开真实设置。整个流程没有发送消息，也没有写入设计文档。
- 四张 Inspector Shader 静态缩略图不随 Wasm 启动包下载。真实打开 Shader Gallery 才读对应 PNG，CanvasKit 使用原图解码。应用 Spark Burst 与一次 Undo 均检查原稿值。桌面仍内置同样图片，Goodies 的动态预览不改走静态路径。

## 复跑

```sh
proof=$(mktemp -d)
node docs/testing/r94-bottom-dock/pen-reference.mjs "$proof/pen-wide" wide
node docs/testing/r94-bottom-dock/pen-reference.mjs "$proof/pen-narrow" narrow
export OPENPENCIL_REPLAY_DAEMON=$PWD/target/release/op-host-web-server
node docs/testing/r94-bottom-dock/replay.mjs target/web-package "$proof/product"
node docs/testing/r94-bottom-dock/shader-gallery-assets.mjs target/web-package "$proof/shader"
```

两个 OpenPencil 复跑器都接受最后一个 `baseline` 参数，用于比对功能落地前的真实包。 [机器可读回执](evidence.json)

同一包已用于 4310。新 Chrome 实际重新下载 Wasm 并绘制 2596 × 2058 画布。正式包压缩后为 6,236,855 B，低于 6 MiB 门槛 54,601 B，原预览稿的哈希保持不变。 [运行回执](preview.json)

这里验证的是桌面尺寸编辑器在匿名参考中的稳态位置、真实输入和覆盖分流。两边的图标光学、选中标签的换行、右侧无名下箭头的后续菜单、附件和流式生成状态未宣称同版。Native 共享实现和测试不代表系统桌面窗口或物理触控已经作过视觉比对。

R125 又实测 820 × 760 的同一覆盖点。两端仍不打开 Zoom，但 Pen 在输入条空白区不聚焦文字。后续实现已纠正 OpenPencil 的空白区抢焦点，保留真实文本区聚焦。 [对照与复跑](../r125-shell-focus/README.md)
