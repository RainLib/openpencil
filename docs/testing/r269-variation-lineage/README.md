# R269 · Exploration lineage and whole-design count

Pen's [AI Agents guide](https://docs.pen.dev/core-concepts/ai-agents#generate-alternatives)
describes sequential iteration building on the previous result. A prior
[signed-out UI capture](../r88-agent-team/evidence/pen-public.json) also shows
the parallel 1–6 strip and **Iteration mode** choices **Layout**, **Style**,
and **Creative**. These captures do not verify signed-in generation,
provider capacity at 5 or 6, or the internal modes' generation policy.

OpenPencil currently creates independent boards in schedule order. The
probe selected two sequential versions in the real composer with separate
loopback models. A genuinely committed before B and peak provider
concurrency was one. Neither B's planner nor its generator received the
unique text A actually authored, and both requests still instructed the
model to create an independent direction. The same browser switched to
**Build separate versions** and found 2–4 enabled and 5–6 disabled.
The [baseline](baseline.json) records only derived facts from those genuine
requests, not complete prompts or credentials.

The independent parallel route and normal split-screen workers are separate
contracts. The next iteration work needs an actual authored predecessor,
defined behavior on failed or stopped candidates, and a replay that observes
the predecessor in the subsequent real request and in the result. A renamed
menu or repeating the original brief would not close the lineage gap.

```sh
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r269-variation-lineage/probe.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out target/pen-alignment-workspace/r269-variation-lineage
```
