# R99 · Floating composer model picker

The compact chevron now opens **Choose model** in place of opening the Agent sidebar. The 18×16 trigger is in R94’s original slot. The shared picker is 240 px wide and anchored 4 px above its right edge. It shows the real saved model catalog, or **No models found** and the existing connect-models action. Its height follows its contents, so the unconfigured card is shorter than the anonymous Pen card. No Pen image/SVG provider rows, sign-in, discovery or generation paths were added. See the [R97 reference and baseline](../r97-composer-controls/README.md).

The draft and its caret are not the search buffer. In the browser, Tab from the focused draft goes to Run Settings and then Choose model. Enter and Space open the dialog, and focus moves to the named search combobox. Arrow keys highlight filtered models and Enter chooses one, without queuing a turn. Enter with no highlighted model stays in the search. Escape or a model choice restores the same draft caret. The browser consumes repeat Enter from the choice even after the dialog closes. The accessibility tree exposes the trigger, its expanded state and dialog relationship, the search value, filtered options and selection. The Agent sidebar, Run Settings, attachment path and selected-layer chips remain separate controls.

## Before and verified behavior

The baseline was replayed with trusted disposable Chrome input at 820×900 and 1298×1029 against the R94–R96 package (`82e4bab7147a5a01475c47b7bd7e64651bba68b850089c3632fa0982a921a9ce`) on isolated daemons. All three floating-chevron clicks moved the toolbar from x=12 to x=398 and exposed no picker. The unchanged blank/selected docks were `[90.5,844,639,44]` / `[20,844,551,44]` narrow and `[329.5,973,639,44]` / `[215,973,639,44]` wide. Both runs used a scratch copy of `r82-scale-tool/fixture.op` and left its authored document unchanged.

From the worker root, use the existing release daemon and a package supplied by the integration owner. No browser command builds or uses port 4310.

```sh
proof=$(mktemp -d)
parent='../feat-对齐pen.dev'
export OPENPENCIL_REPLAY_DAEMON="$parent/target/release/op-host-web-server"
# Before R99, on the unmodified R94–R96 package
node docs/testing/r97-composer-controls/local-replay.mjs "$parent/target/web-package" "$proof/before"
# After R99, set candidate to the owner's freshly built package
node docs/testing/r99-composer-model/replay.mjs "$candidate" "$proof/after"
node docs/testing/r94-bottom-dock/replay.mjs "$candidate" "$proof/r94" verify
```

The candidate replay asserts real pointer opening in blank and selected states, keyboard opening in a multiline draft, unchanged dock and toolbar bounds, Chrome AX output and dialog focus, search/escape isolation, filtered keyboard and pointer choice, and identical closed-draft pixels. It runs with both a fresh empty config and a saved loopback fixture provider. The latter uses a non-secret placeholder and two local test model names for selection only. We confirmed both names appeared in the old sidebar picker when preflighting the fixture on the narrow baseline. Chrome blocks provider, discovery and send routes and the replay also checks that none were attempted. PNGs and JSON contain the trusted inputs and observed results.

Run focused Rust verification only in the build-owning worktree, using its existing target.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui composer_model_picker
bash scripts/cargo-local-verify.sh test --locked -p op-host-web --features canvaskit composer_model_picker_enter_and_ime
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host chat_model_picker
```

The worker ran the baseline and source checks. After integration, all four mounted Web lanes passed at DPR 2. Blank and selected docks held their original bounds. In both saved-provider lanes search filtered the two fixture models, keyboard selection persisted on reopening within the same session, and pointer selection switched back. Escape and selection returned to the identical draft paint. Repeated Enter caused no send, discovery or provider call. See [browser receipts](browser-summary.json) and the [saved-model screenshot](wide-saved-picker.png).

All 15 locale tables now include both new labels. The normal saved-language startup rendered the expected picker and list labels in [Simplified Chinese and French](localized-browser.json). Both shared composer tests and 15 native-host model-picker regressions passed. No native window or signed-in provider subscription was used. The Pen anonymous empty card includes Image/SVG provider rows and was 170 px tall, unlike the data-driven OpenPencil card. The context `+` menu and inline chip deletion remain separate. Pen blank Enter did not open in R97, while OpenPencil intentionally makes the named button activatable with Enter as well as Space.
