# SYS-01 · 可编辑组件变体

[按钮样本](fixtures/component-variants.op)包含四个可编辑组件源和一个引用 Small / Default 的实例。样本不依赖外部资源或账号。在临时副本中操作，原始样本保留为创建变体前的状态。

## 复跑

1. 打开样本。框选四个上方的组件源，不选下方的 Checkout instance。在右侧点击「创建变体」。原有实例仍指向原组件，变体组成为当前选择。
2. 在组的「变体属性」中直接编辑属性名和值。把原属性改成 Size，保留并命名 Small、Large 两个值。点标题旁的 `+` 创建 State，再点 State 旁的 `+` 加第二个值，分别命名 Default、Disabled。新属性和值不会自动复制源。分别选中四个原有组件，在下拉列表给它们指定 Small / Default、Small / Disabled、Large / Default 和 Large / Disabled。源的 `Any` 表示不限制这一属性。选中单一组件源创建组时仍会多出第二个源。[R270 界面和验证](r270-component-variants/README.md)
3. 点「插入关联实例」，确认新实例默认为 Small / Default。点 Large，仅 Size 改变。再点 Disabled，尺寸仍为 Large。用左侧图层面板选中已有的 Checkout instance，把右侧 Label 文案由 Continue 改成 Continue now 并确认。切换 Size、State，文案、橙色圆点和圆角覆盖都随实例保留。未覆盖的宽高与字号来自当前组件源，原组件源仍显示 Button。
4. 在实例的「画布主题预览」点 Mode · Light，切到 Dark。默认和禁用的颜色分别按各自的令牌变为紫色和暗紫色，实例仍选中原来的两个变体值。主题预览使用现有画布主题状态，不创建实例覆盖或撤销步骤。
5. 切换一个变体值，撤销一次，再重做，确认恢复的是同一实例的选择和覆盖。保存副本并重开，再选中 Checkout instance。右侧应显示落盘的两项选择和 Continue now。主题预览回到默认不应改变变体选择。

Web 可从仓库根目录运行 `bash scripts/start-web-rust.sh /path/to/scratch.op`。桌面可用 `cargo build --locked -p op-host-desktop` 构建后打开同一副本。无窗口时可用 `target/debug/openpencil-desktop --render-shots /path/to/scratch.op /path/to/output 1 --full-content` 检查原生 Skia 画面，但不把离屏渲染等同于桌面键鼠验收。

## 持久化及边界

Pen 的公开交互把同父组件组成变体组，在组上声明属性，在实例面板选择值。实例覆盖只改变这一处使用。R270 补了稀疏属性和 `Any`，优先采用更具体的规则，通配源也能保留实例明确选中的值。`.pen` 导入兼容路径不变。[Pen 组件文档](https://docs.pen.dev/design-systems/components#variants) · [公开格式](https://docs.pen.dev/for-developers/the-pen-format)

锁定版本的 Jian 只有 `FrameNode.reusable: Option<bool>` 与 `RefNode.target / descendants`，没有变体节点或轴字段。OpenPencil 把有版本的轴和关联描述放入新建 Group 的现有 `explain` 字段，沿用仓库的编辑器扩展惯例。不新增 Jian 节点类型、不升级文件版本，也不另存副本来模拟实例。每个组合是真实 reusable Frame，实例的选中组合是其原生 `ref`，局部文案、填色和圆角仍是原生 `descendants` 覆盖。不认识组描述的旧读取器仍能绘制保存时选择的链接实例。

已有组件源按同父同类型且唯一同名的后代建立关联，生成的新源沿克隆对应关系建立关联。之后重命名或调整图层顺序不改变 ID 关联。没有对应项的覆盖保留在实例字典，但不会写到不相关的后代。当前支持最多六条属性、每条八个值和六十四个实际变体源。实例区展示最多八个非嵌套实例的纯文本字段。未改变导出、实时协作或库交换合同，变体编辑沿用既有组件编辑的协作限制。

## 自动回归

```sh
cargo test --locked -p op-editor-core -p op-editor-ui -p op-i18n \
  -p op-pen-loader -p op-host-native -p op-host-web \
  --features op-host-native/gl-host,op-host-web/canvaskit --lib --no-fail-fast
python3 tools/export-i18n-catalogs.py --check
bash tools/check-wasm-bundle.sh
```

覆盖单源创建、四组合分配、多个独立实例、按轴切换、主题求值、同名对应和不对应后代、撤销重做及重新解析。两个宿主的测试走可见属性输入和按钮的命中、分发与模型写入，不借助写样本 JSON 完成编辑。

## 本次实测

- **Web CanvasKit** 实际框选、创建、输入轴定义和文案、插入实例、切换两轴、预览 Light → Dark、撤销重做、文件菜单保存并重开。落盘的两个 Ref 仍是 Large / Disabled，文案分别是 Save now 和 Continue now，后者还有圆角 20 和橙色圆点覆盖。四个源仍显示 Button。重开后主题预览回到 Light，仍能继续切换已保存的实例。
- **原生 Skia** 用桌面二进制离屏加载同一份 Web 保存文件，绘制出四源组合及两个实例。两个实例均为 176 × 54，禁用色和文案可见；已有实例的橙色和圆角覆盖保留。原生宿主另有命中、输入、主题、撤销重做及重开的回归，macOS 窗口因锁屏未做键鼠实测，Windows 未跑。
- **Rust** 上述六个库共 5,875 项通过，4 项忽略，0 失败。两端宿主新增的实例面板回归均通过。
