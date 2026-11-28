# R88 · Return to the real Agent Team roster

On the existing release, a running second turn could be off-screen while its older completed roster remained visible. There was no fixed return to the latest team, and the transcript's painted member controls were absent from the accessibility tree. The whole-run Stop is visible in the baseline capture, but the transcript shows only the earlier Kiki and Mochi receipts. The real stream had admitted Kiki, Mochi and Pixel for the later turn, with Kiki at the local generator. [820 × 640 capture](evidence/openpencil-before.png) · [Baseline receipts](evidence/before.json)

The Agent/Chat transcript now keeps **Jump to latest agent team** above the scrollable portion once the current tab has a real recorded team. It scrolls to the latest admitted team's existing records and leaves follow-bottom off while the user inspects them. Normal scrolling back to the end resumes following output. The shortcut does not send a prompt, select canvas layers, or change the draft or document. It does not appear in ordinary chats with no team receipts, or in the collapsed or composer-only surfaces.

Visible records and their separate Stop buttons use the same painted bounds for pointer input and accessibility. Expanding a member exposes its existing assignment, model, execution session and receipt text. A member's Stop uses the original member ID, removes that Stop while its request is outstanding, and moves accessibility focus back to its own record. The terminal receipt still controls the final state. No new scheduling capability, provider identity, conversation, or canvas commit is inferred.

## Verification by surface

| Surface | Evidence and limits |
| --- | --- |
| Public Pen | Fresh anonymous `app.pen.dev` opened in the repository's isolated Chrome reference harness after the embedded browser reported no hardware acceleration. In the offline scratch tab the actual Run settings supported count 2 and both modes. Separate versions revealed model rows and Reset, and switching back hid them. No brief was sent. Pen documents an agent-name conversation menu and Stop current in its desktop workflow. We did not observe an authenticated roster, per-agent conversation, or stop action in Pen. The OpenPencil shortcut returns to receipt records and is not a claim of conversation-menu parity. [Public screenshot](evidence/pen-public-versions.png) · [Observed controls](evidence/pen-public.json) · [Pen's official guide](https://docs.pen.dev/core-concepts/ai-agents#generate-alternatives) |
| Local browser | Baseline reproduced with the read-only root release, real managed daemon, trusted CanvasKit pointer and keyboard input, and two loopback-only deterministic model responders. R14's full replay also passed on that same bundle, including queued-member Stop, sibling commits, two-model parallel execution and save/reopen. The R88 candidate replay is written but was not run against rebuilt artifacts. |
| Native | [R4](../editor-run-settings-r4/README.md) has historical native Skia input and model evidence, and [R14](../sequential-exploration-replay.md) exercises the real Desktop runtime and distinguishes it from OS-window QA. The new `r88_agent_team` native test is authored, not run. It drives real Skia host input and AccessKit actions at both widths against deterministic receipt records. No R88 native binary or OS accessibility session was run. |
| Hosted/Online | Source inspection only. No hosted session, account, provider, or deployment was exercised. The existing Online mode capability and the server's tenant and initiating-stream checks are unchanged. Navigation does not make a new network call. A semantic Stop goes through the same `request_member_stop`, stream token, and daemon route as the existing pointer Stop. [Runtime contract](../agent-team-runtime.md) |

The release used for the baseline is recorded in [its verification manifest](../r82-r84-release/evidence/verification.json). In this dispatch no Cargo command, build, Wasm copy, installation, new target, push or deployment was performed. Scale, Inspector and shell geometry outside the chat transcript were not changed.

The touched Rust passed `rustfmt +1.94 --check`. `git diff --check`, `bash tools/check-file-line-cap.sh`, `bash tools/check-widget-boundary.sh` and `python3 tools/export-i18n-catalogs.py --check` passed. The duplication check passed with the candidate sources and the integration worktree's matching read-only Jian checkout linked into a scratch scan root.

## Exact repro commands

Run from the R88 child worktree. `repo_root` points to the matching integration worktree. The two baseline commands below use its existing artifacts without staging any files into them.

```sh
repo_root=../feat-对齐pen.dev
before=$(mktemp -d)
export PYTHONDONTWRITEBYTECODE=1
python3 docs/testing/r88-agent-team/public_reference.py --out "$before/pen"
python3 docs/testing/r88-agent-team/replay.py --before \
  --daemon "$repo_root/target/release/op-host-web-server" \
  --bundle "$repo_root/target/web-package" --out "$before/roster"
python3 docs/testing/sequential_exploration_replay.py \
  --daemon "$repo_root/target/release/op-host-web-server" \
  --bundle "$repo_root/target/web-package" --out "$before/r14"
```

The following are for the integration owner once the matching R88 bundle and existing native target are available. Omit `--before` to assert the **positive** R88 behavior. The replay scrolls away from the second run, uses the painted shortcut and keyboard activation, opens the queued member's model/session receipt, tabs to its own Stop, and checks the real HTTP `202`, the matching terminal `stopped` receipt, focus recovery, and the surviving live document. The provider fixture is the existing R14 loopback server. It does not generate on either public or hosted Pen.

```sh
python3 docs/testing/r88-agent-team/replay.py \
  --daemon "$repo_root/target/release/op-host-web-server" \
  --bundle "$repo_root/target/web-package" --out "$(mktemp -d)"
bash scripts/cargo-local-verify.sh test --locked -p op-host-native \
  --features gl-host --test r88_agent_team
```

The combined CanvasKit package passes the positive replay. The queued member's
Stop returns a real 202 while A is held. The sequential scheduler confirms B's
Stopped outcome once A settles and B's slot is reached. The recorded provider
calls include A and C only. The terminal receipt removes B's Stop and restores
focus to B's record. The native Skia and AccessKit replay also passes the
same-member focus recovery check. OS assistive technology and Hosted/Online
user flows still require separate verification. This change does not add a
provider conversation history or layer links to committed results.
