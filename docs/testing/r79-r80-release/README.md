# R79–R81 · 编辑器外壳与 Web 滚轮合流验收

**顶部应用栏、暗色画布工具轨和已测 Web 画布滚轮已在同一个正式包复验。** 这不是 Pen 整页、全部工具或所有动效的 1:1 验收。公开参考使用匿名新稿，OpenPencil 使用隔离的本地 daemon 和合成稿件，均未使用个人账号、稿件或系统剪贴板。

| 切片 | 本轮实测 | 尚未对齐 |
| --- | --- | --- |
| R79 顶部应用栏 | Projects 左缘由 58 移到 97 CSS px，Pen 为 97.17。两种窗口 × 深浅主题共四组，通过真实 File、Import、Projects、键盘与 Esc 焦点检查。留白、分隔线没有触发动作，右侧按钮与相邻 Sidebar 的静止像素未变。 | Pen 的品牌菜单、Rubik、浅色底、保存和同步的产品语义仍不同。OpenPencil 显示实际改动状态，不模拟同步。 |
| R80 浮动工具轨 | 宽、窄暗色均为 36 × 404 CSS px。静止面、选中和 Frame 悬停的采样颜色与 Pen 一致。真实 Sidebar 开关不挪样稿画面，Primitives Esc 回原焦点，键盘可回到 Move。测试实际绘制 Ellipse，一次 Undo 恢复原文档。 | Pen 的 Move Tools 和持续式 Scale K 尚未实现。Sticky Note、Primitives 的 Script 与 Import Figma 入口不算对齐。浅色轨道与系统读屏也未在本切片验收。 |
| R81 画布滚轮 | 双宽共 28 个可测的画板位移分量与 Pen 最大差 0.5 CSS px，宽窗 16 个分量精确。原宽窗大滚轮手势从 B 放映变成 C，和 Pen 一样，退出仍在 81%。同镜头旧包原本就会开 C，放映选板逻辑未改。 | 不外推到物理触控板、桌面手势、未测构图或编辑镜头缓动。 |

顶栏截图均为 **Pen／修改前／修改后**。 [窄深](evidence/comparison-narrow-dark.png) · [窄浅](evidence/comparison-narrow-light.png) · [宽深](evidence/comparison-wide-dark.png) · [宽浅](evidence/comparison-wide-light.png)

工具轨在同一窄窗 DPR 2 按 y 对齐裁切，中列取自原包已打开 Sidebar 的参考轨道。三列保留各自的画布内容，轨外背景不计入颜色比较。 [工具轨三列实拍](evidence/rail-narrow.png) · [各端实测、发布包指纹](evidence/verification.json) · [滚轮及真实放映逐项回执](evidence/r81-summary.json)

## 同包回归

- Chrome 实际挂载 CanvasKit。R63 宽深、窄浅普通动效回放均通过，四次提示绘制首显 549.4–577.8 ms，无同 rAF 重复提交。两次首轮冷悬停各观测到一次 rAF 外提交，未按零计。短悬停／离靶负控、键盘放映、编辑和 Undo 均通过。 [浏览器回执](evidence/verification.json)
- R15 原 Shader／SVG／蒙版样稿实际 Play 三次 A→B→A。三次 A→B 首个独立 B 提交均在 800 ms，结束后空闲均零提交。771 次实际提交无同帧重复或 rAF 外提交。这是原转场回归，不是新对齐的 Pen 曲线。 [动效回执](evidence/r15-summary.json)
- Rust 共用代码 61 项顶栏与 2 项 R80 用例通过。Native 真 Skia 的 Slides 11 项和顶栏提示 1 项通过，使用同一套原生 UI 改动的合流快照 `9419a1f1e`。未操作完整 macOS 系统窗口。 [构建与回执范围](evidence/verification.json)

## 固定 Rust 产物

合流发布包取自 `0ce8fda17`。并行工作树只改源码，Rust 构建集中使用根工作树的 `target/`。测试共用 `target/release/op-host-web-server` 和 `target/web-package/op_host_web_bg.wasm`。帧观测站只复制可插桩的 JS，Wasm 用链接。gzip **6,259,872 B**，保留原 **6,291,456 B** 上限，余 **31,584 B**，没有 `env` 导入。

为避免 Wasm 体积越线，原有制图台教程图片改走按需资源加载。正常编辑器不请求这张图，真实点击 File → Drafting table 后请求一次。HTTP 200 返回与原图逐字节相同的 31,394 B，浏览器在不做第二次交互的情况下把占位块改画为照片。桌面仍内嵌原图。 [占位和解码后实拍](evidence/home-photo.png) · [图片请求与像素回执](evidence/verification.json)

## 复跑

分别按各切片 README，从已构建的正式包复跑，无需新建 Rust target 或复制 Wasm。 [R79 顶栏](../r79-app-topbar/README.md) · [R80 工具轨](../r80-canvas-tool-rail/README.md) · [R81 画布滚轮](../r81-canvas-wheel-pose/README.md)

图片验证也使用该正式包和隔离浏览器。它只延迟这一个真实 HTTP 请求，先取样占位，再放行并检查照片和原件。

```sh
proof="$(mktemp -d)"
OPENPENCIL_REPLAY_DAEMON="$PWD/target/release/op-host-web-server" \
  node docs/testing/r79-app-topbar/replay-home-photo.mjs "$PWD/target/web-package" "$proof/home"
```
