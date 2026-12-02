# R89 · 复杂 Scale 的下一组参考

匿名空稿真实操作，加载后断网。先画 100 × 60 的矩形，从普通 Inspector 输入 30°，再用 K、中心锚和 2x 比较。宽窄两窗的显示外接框都是 116.60 × 101.96，而提交后回到 Move 看到的对象尺寸是 200 × 120。宽窗 X/Y 从 −125.30/−164.98 变成 −183.60/−215.96，窄窗的位移也恰好是 −58.30/−50.98，即显示外接框的一半。这里测的是单一旋转矩形，不可外推到旋转父层、翻转或约束布局。

两宽用 Shift 添加第二个矩形，联合外接框为 189 × 120。多选下，K 同样选中倍率，W/H 行到 y129，倍率到 y159，不能直接复用假设单选有名称、组件和 Context 的外壳。真实输入 2x 后分别点击结果，尺寸是 200 × 120 和 116 × 80。窄窗两者 X/Y 为 −177.5/−186 和 84.5/−26。一次 Undo 恢复两者原位和 100 × 60、58 × 40。

第二组真实拖动表明，旋转矩形的手柄和尺寸牌都跟随局部坐标轴，不能拿显示用的外接框当拖动热区。局部右下角拖 1.5x 时，左上角固定。鼠标尚未释放时面板已显示 174.9 × 152.94 和 1.5x，释放后尺寸为 150 × 90。联合多选则有水平包围框、四个白心蓝边 8 px 握把和下方 20 px 蓝色尺寸牌。两宽一拖同时缩放多选成员，一次 Undo 恢复。 [数字宽](evidence/wide.json) · [数字窄](evidence/narrow.json) · [手柄宽](evidence/handles-wide.json) · [手柄窄](evidence/handles-narrow.json)

上一个正式包里，这两个场景都没有 Scale 输入。`b505f38f8` 改为用一份已验证的变换源驱动面板、选框和提交。数字选世界外接框锚点，单旋转手柄选局部对角，多个根走同一世界锚点。先验证全部替换，再写一次历史，拖动中只替换画布草稿。既选父又选子不会重复变换。 [旧包宽](evidence/baseline-wide.json) · [旧包窄](evidence/baseline-narrow.json)

## 合流回放

宽窄两个真实 CanvasKit 窗口上，30° 矩形按 `K` 显示 `116.6 × 101.96`。中心 `2x` 后实际对象为 `200 × 120`，原中心留在同一屏幕点，内描边从 2 变 4。局部角柄的 `[58,1]` CSS px 拖动在按住和释放后都显示 `174.64 × 152.71` 与 `1.5x`，而像素和落盘坐标确认对角固定。这个实际取样和参考的亚像素脚本位移不同。首个候选曾在不移动的释放时由 `174.64` 跳到 `174.90`，`40cbf4955` 给移动和释放配对精确指针坐标，并用固定布局的实际小数尺寸避免重建场景再次取整。

两宽多选面板 y52，W/H y129，倍率 y159，卡片最下 y242。白心 8 px 握把和 `#3d99ff` 尺寸牌实绘，尺寸牌为 63 × 20 CSS px，参考为 62 × 20。`K → 2x` 真编辑两层，拖联合手柄时两个图像同时变化，但文档尚未写入。Esc 取消，正常释放后一次 Undo 恢复全部。正式保存返回 HTTP 200，从实际浏览器文件选择器重开后仍看到缩放结果。未选中的见证对象保持不变。 [产品宽](evidence/product-wide.json) · [产品窄](evidence/product-narrow.json)

这里的旋转视觉用 `.op` 的顺时针内部约定表达，所以样稿 `rotation=-30` 对应参考中的画面。物体绘制位置和外接框是可直接比较的，普通 Move Inspector 的 X/Y 和正负角度约定也还不同。本批未更改文件坐标约定，也没有把旋转父层、翻转、路径、组件实例或非自由布局加入白名单。

```sh
proof="$(mktemp -d)"
node docs/testing/r82-scale-inspector/pen-reference.mjs "$proof/wide" wide --complex
node docs/testing/r82-scale-inspector/pen-reference.mjs "$proof/narrow" narrow --complex
node docs/testing/r82-scale-inspector/pen-reference.mjs "$proof/wide-drag" wide --handles
node docs/testing/r82-scale-inspector/pen-reference.mjs "$proof/narrow-drag" narrow --handles
OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server \
  node docs/testing/r89-scale-complex/replay.mjs target/web-package "$proof/op"
```

[可编辑样稿](fixture.op)。回放使用独立临时目录和服务端口，不改 4310 打开的用户稿。
