# R89 · 复杂 Scale 的下一组参考

匿名空稿真实操作，加载后断网。先画 100 × 60 的矩形，从普通 Inspector 输入 30°，再用 K、中心锚和 2x 比较。宽窄两窗的显示外接框都是 116.60 × 101.96，而提交后回到 Move 看到的对象尺寸是 200 × 120。宽窗 X/Y 从 −125.30/−164.98 变成 −183.60/−215.96，窄窗的位移也恰好是 −58.30/−50.98，即显示外接框的一半。这里测的是单一旋转矩形，不可外推到旋转父层、翻转或约束布局。

两宽用 Shift 添加第二个矩形，联合外接框为 189 × 120。多选下，K 同样选中倍率，W/H 行到 y129，倍率到 y159，不能直接复用假设单选有名称、组件和 Context 的外壳。真实输入 2x 后分别点击结果，尺寸是 200 × 120 和 116 × 80。窄窗两者 X/Y 为 −177.5/−186 和 84.5/−26。一次 Undo 恢复两者原位和 100 × 60、58 × 40。

OpenPencil R85 已在本地预览可试，但这两种仍不进变换白名单。后续验收需要同时证明旋转后的画布外接框、位置不漂移、尺寸及描边按同一比例提交、多选只变换各选中根节点，以及一次 Undo 回滚。 [宽窗观察](evidence/wide.json) · [窄窗观察](evidence/narrow.json)

```sh
proof="$(mktemp -d)"
node docs/testing/r82-scale-inspector/pen-reference.mjs "$proof/wide" wide --complex
node docs/testing/r82-scale-inspector/pen-reference.mjs "$proof/narrow" narrow --complex
```
