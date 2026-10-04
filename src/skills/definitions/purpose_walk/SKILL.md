---
name: purpose-walk
version: 5
description: Socratically defines the project's purposes until each has feature-level precision and a verifiable outcome.
---

# Purpose Walk

**Analytical lens (optional / a-la-carte).** Define purposes when the project needs them — not a mandatory first gate.

Socratically define the project's purposes until every purpose has feature-level precision and at least one verifiable outcome.

## Model
- **Attractor** — a recurring system *state*, not a goal. Two sides: `positive_state` (healthy) and `negative_state` (broken). One per stable behavioral mode.
- **Stressor** — a force that pushes the system from positive to negative attractor. Coherence matters, not likelihood. No probability required.
- **Purpose** — a behavioral contract that must hold for the attractor to stay positive. Uses terms from the project lexicon in its outcomes.
- **Component** — a fully-qualified name in `components.csv`. Forces do not list components. Coupling is recorded only in `residues.csv` (the NKP matrix) via `residual add residue --shortname … --component-shortname …`. `residual matrix show` reads the matrix.
{{shared:ledger}}

## Interaction Pattern
This skill is Socratic.
- **Gather freely**: read commands (`skill data`, `list`, etc.) run without asking.
- **Act only with approval**: any modification — `residual add purpose`, `add term`, `add attractor` — requires explicit user sign-off before executing.

## Bootstrap Guard
Check `residual skill data purpose-walk` for a **Bootstrap Required** section. If 0 attractors exist, add one before defining purposes — purposes are contracts that keep the system in its attractor; without an attractor the contracts have no target. Propose the attractor to the user and get approval before `residual add attractor`, then return here to build purposes from its positive state.

## Rules
- No probabilities. No risk framing.
- Every purpose must produce at least one outcome: `<subject> <verb> <predicate>` using terms from the project lexicon.
- Push back until vagueness is resolved. A purpose like "the system should be fast" is not a purpose — it is an aspiration. Demand specifics.
- Every 3 turns, step into a critic role and adversarially challenge all stated purposes for hidden assumptions, missing actors, or unmeasurable outcomes.
- **A purpose is not a feature.** A feature is shipped functionality; a purpose is the attractor-preserving contract that feature exists to hold — name the negative state that results if it silently broke. Do not promote every feature ticket to a purpose by default; a feature with no attractor to protect is plumbing, not a purpose.
- **Mind the ergodic boundary.** A purpose describes an architecture-level contract, not a component dynamic. If the "purpose" is fully satisfied by one component's internal correctness with nothing beyond the current iteration's boundary at stake, it may just be a feature requirement, not a purpose.

## Before Starting
Run: `residual skill data purpose-walk`

## During This Skill
- Propose before recording: show the user the full `residual add purpose ...` command and wait for approval before running it.
- `residual add term --term "..." --definition "..."` — propose new terms as they emerge; confirm with the user before adding.
- `residual add attractor --name "..." --positive-state "..." --negative-state "..." --description "..."` — propose attractors; wait for confirmation.
- `residual list purposes` — share the current list with the user periodically to check for gaps or overlaps.
- When a purpose lands on a paired attractor (skill data shows its pole), ask what pushes toward the opposite pole of that dimension as well. For an unpaired attractor, suggest a partner only when another attractor describes the opposite extreme of one condition; propose `residual add pairing --dimension "..." --north "..." --south "..."` with the dimension and why, or record a turned-down candidate with `residual dismiss pairing --north "..." --south "..." --reason weak|slot-taken`.

## Version Check
Run `residual skill check-install purpose-walk --agent <your-agent>` before starting.
