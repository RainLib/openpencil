# R268 · Selecting an agent's conversation

Pen documents an agent-name menu in Chat for reading the separate agent
conversations after a run of Build separate versions. This observation is
from [the official guide](https://docs.pen.dev/core-concepts/ai-agents#generate-alternatives),
not from an authenticated Pen window. The guide also describes sequential
exploration in which each iteration builds on the previous result. That is
a separate contract from independently generating complete versions in order.

The OpenPencil probe presses the real composer controls on an isolated Web
workspace, runs the existing two loopback models and opens the latest roster.
Both versions reach the live document. The roster can open execution receipts
and stop an individual member, but offers no selector for that member's
conversation. The stream carries distinct `team` lifecycle receipts and sends
each named narration line as an ordinary `thinking` string without member
identity. The later held-run replay keeps the existing individual Stop and
sibling commits under test.

The [baseline receipt](baseline.json) records the exact mounted Wasm, two
distinct local model assignments, both authored results, ten top-level
lifecycle events, and zero typed member associations in 24 narration frames.

The desktop classic pump has separate screen-group bubbles, but a screen
group number alone does not address an execution across turns or nested
directions. The variant scheduler already knows the exact parent member at
`variants_run::run_variants_inner`. The eventual conversation view should
carry that identity before formatting or merging progress. It should reuse
the current Chat records and preserve all-agents reading, stopped results and
the initiating stream's Stop capability. It must not present a local
execution ID as a provider conversation ID, or introduce provider-private
reasoning into the transcript.

```sh
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r268-agent-conversations/probe.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out target/pen-alignment-workspace/r268-team-baseline
```
