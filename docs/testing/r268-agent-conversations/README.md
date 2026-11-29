# R268 · Selecting an agent's conversation

Pen documents an agent-name menu in Chat for reading the separate agent
conversations after a run of Build separate versions. This observation is
from [the official guide](https://docs.pen.dev/core-concepts/ai-agents#generate-alternatives),
not from an authenticated Pen window. The guide also describes sequential
exploration in which each iteration builds on the previous result. That is
a separate contract from independently generating complete versions in order.

The baseline probe presses the real composer controls on an isolated Web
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
directions. The whole-design scheduler now stamps the admitting member ID
before host formatting and merging. The Web stream adds versioned
`teamNarration` to allowlisted public milestones without changing the
aggregate text or lifecycle frames. Desktop uses the same attribution and
applies it in receipt order. Unscoped, unsupported, and terminal narration
cannot populate an individual conversation.

The Chat selector opens the submitted brief and only that member's real
progress and receipts. **All agents** returns to the previous aggregate
position. An expanded member record opens a conversation from an older run
in the same Chat. Selecting a member is read-only and does not start a new
provider chat, discard the draft, change the design, or alter Stop authority.
The Desktop regression runs the real host and loopback models, including
selecting a settled member before a second turn and cancellation. It does
not open a macOS system window. The browser replay exercises a real managed
loopback daemon, not signed-in Pen or a hosted-account policy.

```sh
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r268-agent-conversations/probe.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out target/pen-alignment-workspace/r268-team-baseline
```

Run the positive replay against a current bundle and daemon from the same
source. It covers pointer and keyboard selection, two viewports, a settled
older conversation, independent simultaneous providers with live updates,
and a queued member stopped via the real HTTP control and terminal receipt.

```sh
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r268-agent-conversations/replay.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out target/pen-alignment-workspace/r268-team-conversation-replay
```

The first optimized candidate measured 6,295,895 gzip bytes and failed the
original 6 MiB limit by 4,439 bytes. The browser now fetches the six original
provider SVG paths as one fixed same-origin asset only when the first provider
mark is drawn. Native embeds the exact same paths. The provider test checks
no fetch during anonymous startup, one successful asset request for the
model chooser, and CanvasKit drawing the original Anthropic and OpenAI
paths even when the first fetch is delayed. Neither the authored document
nor its disk file changes.

```sh
OPENPENCIL_REPLAY_DAEMON="$PWD/target/debug/op-host-web-server" \
  node docs/testing/r268-agent-conversations/provider-logos.mjs \
  target/web-package-build target/pen-alignment-workspace/r268-provider-logos
```

The [optimized package receipt](release-result.json) ties all browser
observations to one served Wasm fingerprint. The editor passed the unchanged
6 MiB limit at 6,288,007 gzip bytes, with 3,449 bytes to spare and no
`env.*` imports in either Wasm module. On that package, each completed serial
member exposed nine of its own progress lines. The active parallel member
grew from four lines to nine without showing its sibling's narration. The
same build passed the two Web entry points, the read-only component library
with review, and the mounted Canvas Play fade. The two existing preview
ports kept their previous fingerprints.
