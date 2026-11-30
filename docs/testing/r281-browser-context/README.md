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

## End-to-end gate still open

The new guest record is not yet wired into the Rust composer or requests. Complete that link before treating Browser-to-Chat parity as verified. Only the active Browser session and picker generation can replace this chip. Show it alongside canvas selection and manually selected attachments. Dismissal, a canceled picker, removal, replacement, navigation and document changes must not let a stale or undisclosed selection reach a later turn. Use the actual visible label and a tested selector. The same selected box must still be importable whether or not its chat reference is retained. Verify one deliberate send using a synthetic provider interception, with an unchanged design document, and no provider call on hover or selection alone.
