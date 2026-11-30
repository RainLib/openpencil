# R281 Browser selection context

## Reference

The installed Pen 1.2.27 editor's packed `out/editor/assets/index.js` has SHA-256 `78a6db99580bad6c2eade66b92ec2911e68854747ad347c521a866a843bcb0c6`. The verified member's byte offsets distinguish three separate behaviors.

| Offset | Observed behavior |
| --- | --- |
| 5,804,739 | The active sidebar exposes its loaded URL and committed pick. |
| 6,178,823–6,180,988 | The composer reference is structured as a DOM element with a selector and optional label, and is rendered independently of the authored text. |
| 6,403,685 | The agent's app-state summary reads that sidebar state and describes the active selected path. |
| 10,081,821–10,082,790 | A committed browser-picker update attaches or replaces the DOM-element reference. The short chip uses the optional component name and the element tag. This is separate from canvas selection references. |

These findings are static evidence for the installed build, not a measurement of a signed-in agent run. No shipped code was copied into OpenPencil. The public guides separately describe [editable Browser import](https://docs.pen.dev/core-concepts/import-and-export#web-pages-desktop-app) and [canvas selection context](https://docs.pen.dev/core-concepts/ai-agents#add-context).

## Implemented and verified

The native picker now exposes revisioned metadata from the same committed element it uses for editable import. It has no page messaging handler and publishes no hover. An observer waits for a committed change, a renderability change or cancellation in the existing private WebKit world. The record contains the tag, a short label and bounded selectors. Each selector is checked against the actual selected node inside its own document or shadow root. Duplicate IDs fall back to a structural path. It does not copy page text, form values, an HTML subtree or a screenshot. An explicit `data-component` name is displayed if it is a short identifier; component names are not guessed from a site's private framework state.

The real system-WebKit replay below selected an article through trusted input, saw the parent switch without a second pick, resolved the original element even with a duplicate ID, and received an empty context on removal and Escape. The existing exact box, scroll, editable subtree and pixel-identical screenshot assertions still pass. The harness used its own never-shown nonpersistent window.

```sh
swift docs/testing/r278-browser-picker/verify.swift
```

## Native integration

macOS observes revisions in the selected guest and binds them to the mounted sidebar, picker generation, document page and active chat. A committed pick shows a removable Browser chip in the same context strip as file, skill and font references. Breadcrumb changes can replace it. Old tabs and picker callbacks cannot restore stale references, and a selection that has changed before the corresponding chip is published is revoked before a queued send. Removing the chip does not remove the inspected element or change the design. A deliberate send gives the selected reference to the provider as structured user data, without changing authored transcript text or promoting page-controlled values into system instructions. Remote references use the validated address without credentials, query or fragment. A local file path is not transmitted.

The fixed native target consumed the [actual system WebKit selection receipt](picked-context.json) in the render host. Its accessibility tree exposed the exact removable chip. Removal preserved the text, did not queue a turn and kept the reference out of the next deliberate send. Reapplying the captured fixture included the exact selector and label in a provider request assembled by the production context adapter. The document remained unchanged. The capture-provider test intercepted the complete request without a real model call. Scope tests cover different docks, generations, documents and chats.

The [native composer render](chat-chip.png) shows the Browser chip above the draft text. This is the actual Skia editor render using the synthetic selection, without mounting a foreground window. Set `OP_R281_CHIP_PNG` to a scratch PNG path to write this screenshot when the Desktop test runs.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop browser_chat_context
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib chat_turn_context
```

The replay combines a real, never-shown WKWebView picker with the native editor host and an intercepted provider boundary. It does not claim a signed-in or foreground mouse-to-model run, full framework component-name discovery, or DOM selection from cross-origin Web iframes.
