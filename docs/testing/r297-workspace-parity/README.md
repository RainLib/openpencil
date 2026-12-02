# Dashboard, Browser, Inspector and inline draft checks

The macOS Dashboard crash reproduced on a document with visible Layers.
Opening Home replaced the editor accessibility root with a modal tree, then
appended Layers visibility controls whose parent had been removed. The native
AccessKit consumer rejects that update. Modal assembly now stops at the
Dashboard or Goodies tree, and the Layers producer also checks that the panel
is present. The regression walks every published node from the Window
before opening Home, in the dialog, and again after closing it.

## Browser import and preview

The importer removes anonymous empty wrappers with no paint, and a narrowly
bounded class of empty noninteractive glow decorations with very low opacity
and heavy blur. Named and styled boundaries, the selected capture root, and
ordinary foreground and backdrop blurs survive. The RainLib capture no longer
creates the oversized 600×600 background layer. Its search button still
captures an 8 CSS px backdrop blur. Layout badges describe the source flex,
grid or stack arrangement without rerunning layout on the measured geometry.

An authored Browser selects on the first click, activates on a stationary
double click, and does not move the canvas camera. The move grip is separate.
A phone preset now writes a 390×844 layer, with its original responsive size
restored on returning to Responsive. Preview uses the same guest on return to
the design page, but one document cannot inherit another's guest. Native
preview displays the compact address capsule, blue outline and import actions.
Web embedding still follows the destination's policy.

## Inspector and composer

Frame and rectangle Inspectors keep the full-height card. The Design
Inspector copies or exports live HTML and HTML with self-contained Tailwind
utilities for the same supported subset as Layers → Copy as. Its settings
gear still opens the existing advanced code panel. Unsupported graphics
retain the regular export commands. No model is required for static markup.

The professional composer lays out actual attachment files, fonts, skills
and layer references together with authored UTF-8 text. Pointer selection,
IME, wrap, navigation, and undo use the same draft geometry. The packaged
Chrome replay stages a real local test file and checks the final outgoing
request via a local mock, without contacting a model provider.

## Replays

Use the shared Cargo target and a fresh scratch directory for artifacts.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib top_bar_home_tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib browser_canvas_input_tests
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib
bash scripts/cargo-local-verify.sh test --locked -p op-html --lib snapshot
node docs/testing/r275-browser-canvas/adapter-replay.mjs "$scratch/adapter"
node docs/testing/r275-browser-canvas/replay.mjs "$scratch/browser" "$web_package" target/debug/op-host-web-server
node docs/testing/r279-chat-mentions/replay.mjs "$web_package" "$scratch/draft" wide pinned
node docs/testing/r279-chat-mentions/replay.mjs "$web_package" "$scratch/draft-narrow" narrow pinned
```

The [Browser capture witness](../r294-browser-effects/README.md) also covers
the real RainLib page, a named picked subtree, the two preserved blurs, and
the two deleted boxes. The reference capture checks these states rather than
claiming pixel-identical output across sites, effects and unavailable fonts.
