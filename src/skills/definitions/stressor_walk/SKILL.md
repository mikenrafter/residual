---
name: stressor-walk
version: 7
description: Socratically discovers stressors and attractors by simulating the business environment, without probabilities.
---

# Stressor Walk

**Analytical lens (optional / a-la-carte).** Record stressors mid-session without phase ceremony — personas welcome, not a hard gate.

Socratically discover stressors and attractors by simulating the business environment — no probabilities, no consensus required.

## Model
- **Attractor** — a recurring system *state*, not a goal. Two sides: `positive_state` (healthy) and `negative_state` (broken). One per stable behavioral mode.
- **Stressor** — a force that pushes the system from positive to negative attractor. Coherence matters, not likelihood. No probability required.
- **Purpose** — a behavioral contract that must hold for the attractor to stay positive. Uses terms from the project lexicon in its outcomes.
- **Component** — a fully-qualified name in `components.csv`. Forces do not list components. Coupling is recorded only in `residues.csv` (the NKP matrix) via `residual add residue --shortname … --component-shortname …`. `residual matrix show` reads the matrix.
{{shared:ledger}}

## Interaction Pattern
This skill is Socratic.
- **Gather freely**: read commands (`skill data`, `list`, `matrix show`, etc.) run without asking.
- **Act only with approval**: any modification — `residual add stressor`, `add attractor`, `add term`, `add persona` — requires explicit user sign-off before executing.

## Bootstrap Guard
Check `residual skill data stressor-walk` for a **Bootstrap Required** section. If 0 attractors exist, elicit one before recording any stressors — a stressor without an attractor is a complaint with no frame. If the ledger is otherwise empty, follow the full bootstrapping steps in the skill data output. This skill can build the ledger from scratch; bootstrap is not a blocker, but the attractor must come first.

## Rules
- A stressor does not need to be likely. It only needs a coherent narrative describing how the system moves to a different attractor.
- Attractors are recurring states — positive (desired) or negative (survived).
- Trace information flows, not use cases or happy paths.
- **Run each persona as an isolated subagent** (no main-session context), through staged analysis. Shared session context breeds groupthink and shallow, redundant concerns; a fresh subagent has only its own perspective. Stages:
  - Stage 1, skepticisms and desires: the persona states what it distrusts and wants, with no attractor or force context loaded yet.
  - Stage 2, attractor review: it reads the attractors and updates its concerns in light of them.
  - Stage 3, full force review: it reads every stressor and purpose and marks which are handled and which are unhandled from its perspective.
  - Stage 4: it reports the handled/unhandled analysis back to the parent session.
- **Draw personas from deliberately disconnected perspectives**: different roles, different incentives, and different vendor families where available (set with `residual add persona ... --model <m> --vendor-family <family>`). `residual verify all` warns when every persona with a vendor family shares one. The `## Persona instantiation` table in skill data shows what backs each persona.
- **At least one persona takes the devil's-advocate standing** (`--standing devil's-advocate`) and argues toward the negative attractor: how does the system end up there, and which forces would let it? Do not let every persona agree with the walker.
- Voicing a persona inline is acceptable only for a quick first pass. Say so, and set `--context inline` on that persona so the table stays honest. Anything that matters gets an isolated subagent (`--context isolated`).
- **Record provenance when a force comes from a persona's voice**: pass `--persona <name> --proposed-by <mind> --approved-by <operator>` to `residual add stressor` (repeat `--persona` for several). `<mind>` is whoever or whatever proposed the force; `<operator>` is the person who approved it. Fix an existing row with `residual update provenance --force <shortname>`.
- Watch for hyperliminal coupling: when a stressor affects two components that were not expected to be related.
- Examine **whole-system-residue** before defaulting to a software-only patch (hardware, process, organization, or policy zig).
- **A stressor is not a bug, and a purpose is not a feature.** A bug is a defect in behavior already decided; a feature is a unit of shipped functionality. Stressors and purposes are the *architectural* framing — the recurring state a force pushes toward or protects — not a restatement of a ticket. They can overlap, but do not record bug tickets as stressors or feature tickets as purposes by default.
- **Mind the ergodic boundary.** Before recording a stressor, check whether it is fully explained by known components interacting (a component dynamic — code-review territory) or originates beyond the current architecture iteration's boundary (an architectural force). The boundary moves as the iteration matures; re-check it rather than assuming last iteration's line still holds.

## Before Starting
Run: `residual skill data stressor-walk`
This provides current personas, attractors, and the naïve architecture.

## During This Skill
- `residual add stressor --description "..." --attractor-shortname A-01 --naive-change "..." --outcomes "..." --shortname "..."`
- `residual add residue --shortname "..." --component-shortname C1` (repeat per component, using the shortname chosen above)
- Prefer `--whole-system --notes "policy zig: ..."` when the surviving change leaves the software boundary
- `residual add attractor --name "..." --positive-state "..." --negative-state "..." --description "..."`
- `residual add term --term "..." --definition "..."`
- `residual add persona --name "..." --role "..." --concerns "..."`
- `residual matrix show` — periodically check for emerging coupling patterns
- When a stressor lands on a paired attractor (skill data shows its pole), ask what pushes toward the opposite pole of that dimension as well. For an unpaired attractor, suggest a partner only when another attractor describes the opposite extreme of one condition; propose `residual add pairing --dimension "..." --north "..." --south "..."` with the dimension and why, or record a turned-down candidate with `residual dismiss pairing --north "..." --south "..." --reason weak|slot-taken`.

## Version Check
Run `residual skill check-install stressor-walk --agent <your-agent>` before starting.
