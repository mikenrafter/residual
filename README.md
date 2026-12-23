# residual

A CLI that helps you practice Residuality Theory on a real codebase — with your coding agent as a Socratic partner.

This project is a **slight expansion** of Barry O’Reilly’s Residuality Theory: the original method centers on **stressors**, attractors, residues, and the NKP matrix. Here, **purposes** are added as complements to stressors and both are generalized as **forces**, with extra tooling (lexicon, git integration, tagging, naïve-draft) drawn from other sources. See [What is whose?](#what-is-whose) and [Sources of inspiration](#sources-of-inspiration).

Most architecture work tries to predict the future (risk scores, edge cases, “what if” lists). Residuality Theory takes a different path: you walk the problem, notice the recurring situations a system falls into (**attractors**), and record the small changes that would let it survive those situations (**residues**). You do this without assigning probabilities. The goal is not a perfect forecast — it is an architecture that still works when the unexpected arrives.

`residual` operationalizes that method (plus the small expansions above). It stores your walks as structured project data, keeps language consistent, and hands your agent focused skill prompts. Usage is **a-la-carte**: pick the lens you need, mid-session, without a rigid ceremony. Verify enforces structure, not phase order.

## Demos

Selected excerpts from real sessions — the methodology being used on its own codebase.

- [**Naive draft on residual itself**](demos/naive-draft-dogfood.md) — Running the
  `naive-draft` skill on this repo: surfacing `skill-stub-burden`,
  `absent-metadata-session`, and `residuals-incongruence` as live stressors from
  a real architectural walk.

- [**Purpose-walk: product purposes and actor terms**](demos/purpose-walk-product-purposes.md) — A
  full purpose-walk on this repo: discovering that P-01–P-07 only described tooling
  plumbing, then adding eight product purposes, eight terms (`operator`,
  `residual-architecture`, `probability-framing`, and more), and a structural change to
  attractors (dual positive/negative states instead of valence labels).

- [**Stressor-walk: session lifecycle, write integrity, matrix identity**](demos/stressor-walk-session-lifecycle.md) — Walking
  four lanes (A–D) on the `residual` codebase itself: surfacing the version-mismatch
  stressor, the super-strict-mode edge case, the session-lock concept (S-29/P-18), and
  why a diagonal matrix means free-text component labels are hiding coupling.

## Learn the method

Start with O’Reilly. The practical + philosophical pair is sold together:

**[Residues and The Philosophy of Software Architecture](https://leanpub.com/b/residues)** (Leanpub bundle) — *Residues: Time, Change, and Uncertainty in Software Architecture* plus *The Architect’s Paradox*.

Repo notes under `research/` are companions for this codebase; the books are the place to learn Residuality Theory itself. For everything else this tool borrows, see [Sources of inspiration](#sources-of-inspiration).

## Concepts (gentle tour)

You do not need the full theory to start. These ideas are enough to use the tool:

1. **Stressors** (O’Reilly) — A coherent story of how the wider world moves the system. No scenario is too outlandish.
2. **Purposes / forces** (this project) — Purposes complement stressors (what you intend vs what the world may do); together they are **forces**. The same abstraction runs at any scale of the hyperliminal system — not software-only. Forces carry **outcomes** — short, checkable statements — and a naïve change idea. They do not list components directly.
3. **Residues** — The unit of architectural change: what is left after stress or intent. In this tool, a residue maps one force to one component (or to the whole system when the answer is hardware, process, organization, or policy).
4. **Attractors** — Recurring states the system returns to. Here each has a **positive state** and a **negative state**.
5. **NKP matrix** — A table of forces × components. Shared marks in a row reveal hidden coupling. Fusion and fission suggestions come from that pattern.
6. **Lexicon** (tooling) — Shared vocabulary so outcomes and shortnames stay coherent as the project grows.

Deeper ideas (criticality, residual index, hyperliminal coupling, walks) are in O’Reilly’s books and in `research/nkp-residuality-theory.md`.

## Quick Start

```bash
# In a Nix environment
nix develop   # enter devShell (residual is on PATH)
cargo build --release

# Initialize residual/ in your project
residual init

# Install a skill for your agent, then load project context into the session
residual skill install purpose-walk --agent claude
# Launch the /residual-purpose-walk skill once initialized
claude
```

Coming from an older `residual/` layout? Run `residual migrate` to normalize lexicon, attractor ± states, and v4 shape (coupling in `residues.csv`, not on force rows).

## Workflow

**A-la-carte by design.** Skills are optional analytical lenses — invoke only what the moment needs. There is no mandatory skill sequence; `verify` cares about residual structure, not which ceremony you ran.

```
purpose-walk · naive-draft · stressor-walk · integrate · FMEA · ATAM · defense-walk · tdd-implement
```

A common early pass is still *purpose → naïve draft → stressor walk → integrate*, then FMEA/ATAM when you want structured critique — but that path is a suggestion, not a gate. Record a force or residue whenever it appears.

Each step writes into `residual/`:

| File | Contents |
|---|---|
| `stressors.csv` / `purposes.csv` | Forces: shortname, naïve change, outcomes, attractor (no component lists) |
| `residues.csv` | NKP coupling matrix (force × component, `1`/empty) |
| `components.csv` | Fully-qualified component registry (proposed/actual status) |
| `attractors.csv` | Attractors with positive and negative states |
| `lexicon.csv` | Domain terms (with aliases) used by outcome validation |
| `iterations/<n>.md` | Architecture snapshots (N, K, notes, Ri when recorded) |
| `provenance.csv` | Per force: who proposed it, who approved it, which personas voiced it |
| `personas/<name>.md` | Stakeholder voices for walks and ATAM, plus what backs each one (model, vendor family, standing, context) |
| `research/<source>.md` | Research notes from external documents |

## Skills

Skills are agent-agnostic prompt documents embedded in the binary. Install a-la-carte — only the lenses you actually use.

```bash
residual skill list                          # list skills with version + token estimate
residual skill show purpose-walk             # print skill definition
residual skill install purpose-walk \
  --agent claude                             # install for that agent
residual skill install all --agent claude    # install every skill for that agent
residual skill install all --agent all       # install every skill for every agent
residual skill check-install purpose-walk \
  --agent claude                             # verify installed version matches binary
residual skill data purpose-walk             # print current project context for this skill
```

Supported agents: `claude`, `cursor`, `copilot`, `agnostic`. Installed skills are **passthrough stubs** (a few lines pointing at `residual skill show <name>`) — methodology lives in the binary, so a stub never drifts out of date; `residual skill check-install` just confirms the stub is in that shape.

Every skill session's `residual skill data <name>` output is stitched together with a **guru** block: short, embedded guidance snippets (definitions of attractor/stressor/purpose/persona, the ergodic boundary, whole-system-residue, walk cadence) auto-attached per skill so the operator and agent share the same primitives without re-deriving them each session. `residual skill list` shows the token cost each skill's guru block adds.

## Live-Editing View

```bash
residual view                 # render a self-contained HTML snapshot of the force landscape, print its path
residual view --defense       # include the defense ledger (meta forces + defense artifacts)
residual serve                # serve the same view on loopback (default port 8787) for live browsing
```

The view is **read-only and ephemeral**: it never mutates `residual/` directly. Instead it lets you edit forces, components, and couplings in the browser and stages the equivalent `residual add`/`update`/`remove` commands (or a ready-to-run bash script) for you to copy and execute — the CLI remains the sole write path. It also accepts pasting CLI output back in (bidirectional import) to merge external edits into the same staged-command view.

## Editing Existing Records

```bash
residual update stressor --shortname my-stressor --description "..."
residual update purpose --shortname my-purpose --outcomes "..."
residual update attractor A-01 --positive-state "..."
residual update component my-component --status actual
residual update term my-term --definition "..."
residual update persona my-persona --concerns "..."
residual update provenance --force my-stressor --proposed-by claude --approved-by operator --persona alice
residual update pairing --id AP-01 --dimension "..."
residual remove pairing --id AP-01
```

`add`/`update`/`remove` all guard against **concurrent drift**: each records a snapshot hash of `residual/` at the start of a mutating session, and refuses to write if the files changed outside that session (pass `--force` to overwrite after inspecting the diff yourself).

## NKP Matrix

```bash
residual matrix show          # table: force shortnames × components
residual matrix calc          # N, K, K/N
residual matrix criticality   # criticality assessment
residual matrix fusion        # components safe to merge (identical stress patterns)
residual matrix fission       # components under excessive stress (high K)
residual matrix ri \
  --stressors 10 \
  --naive-survived 3 \
  --residual-survived 8       # Ri = (8-3)/10 = 0.5
```

## Data Management

Prefer **force then residue**: record the purpose or stressor, then map which components (or the whole system) carry the change.

```bash
residual add attractor --name "..." --description "..." \
  --positive-state "..." --negative-state "..."

residual add stressor --description "..." --attractor-shortname A-01 \
  --naive-change "..." --outcomes "..." --shortname "..."
residual add residue --shortname "..." --component-shortname my-component

# When the surviving change is not software
residual add stressor --description "..." --attractor-shortname A-01 \
  --naive-change "..." --outcomes "..." \
  --whole-system --notes "policy zig: ..."

residual add purpose --description "..." --attractor-shortname A-01 \
  --feature "..." --outcomes "..."
residual add term --term "..." --definition "..."

# Pair two attractors at opposite poles of one dimension (optional; one pairing per attractor)
residual add pairing --dimension "..." --north "Attractor Name" --south "Other Attractor"
# Record a candidate pairing you turned down: weak (not opposite extremes) or slot-taken
residual dismiss pairing --north "..." --south "..." --reason weak

residual list stressors / purposes / attractors / pairings / terminology / residues / personas / iterations
```

### Provenance and persona instantiation

Record who is behind each force. When a persona voiced a stressor or purpose, say so; `residual add` writes a row to `provenance.csv`:

```bash
residual add stressor --description "..." --attractor-shortname A-01 \
  --naive-change "..." --outcomes "..." --shortname "..." \
  --persona alice --proposed-by claude --approved-by operator   # same flags on `add purpose`
residual update provenance --force my-stressor --approved-by operator
```

`--persona` repeats and must name an existing persona. A missing `--proposed-by` still saves the force, with a note. `residual list personas` shows the forces each persona voiced, read from `provenance.csv`. Persona files no longer list forces.

Say what backs each persona, so a walk can tell a genuinely separate viewpoint from the same model talking to itself:

```bash
residual add persona --name carol --role "..." \
  --model opus --vendor-family anthropic \
  --standing devil's-advocate --context isolated   # context: isolated | inline
residual update persona --name carol --model gpt-5 --vendor-family openai
```

`skill data stressor-walk` (and `purpose-walk`) show these in a `## Persona instantiation` table and suggest a `devil's-advocate` persona or an isolated subagent when either is missing. `residual verify all` warns, without failing, when two or more personas set a vendor family and all of them match (`ai-model-monoculture`).

Ledger from before provenance existed? `residual migrate provenance` prints how to scan your Entire history; once you have, `residual migrate provenance --history-scanned` backfills `provenance.csv` from the old persona links and strips them from the persona files.

Metadata writes require a short-lived authorization when the git sidecar is enabled: `residual write authorize` (default 30 minutes) before your first `add`/`update`/`remove` of a session. This is a deliberate friction point, not a bug — it keeps agents from mutating the ledger outside an intentional working session.

In a linked git worktree, the sidecar gives each worktree its own metadata branch, `<base>--wt-<worktree name>`, so parallel worktrees don't overwrite each other's ledger. The branch is forked from the base metadata branch on the first write; reads use it when it exists and the base otherwise. When the worktree's work is done, merge it back with `residual branch merge-worktree <name>` (`--commit-msg`, `--push` optional). `residual skill data integrate` lists worktree branches that are still unmerged. This is on by default; set `worktree_branch = false` under `[storage]` to have every worktree share the main metadata branch.

## Defense Ledger

A parallel, isolated ledger for **meta forces** — pressure on the *practice* of residuality itself (management skepticism, org friction, prospect objections) rather than on the project under architecture. It never mixes with the main stressors/purposes/attractors:

```bash
residual add meta-attractor --name "..." --positive-state "..." --negative-state "..." --description "..."
residual add meta-stressor  --description "..." --shortname "..."
residual add meta-purpose   --description "..." --attractor-id MA-01 --naive-change "..." --outcomes "..." --shortname "..."

residual add defense-persona   --name "..." --body "..."   # a simulated outside audience, not a project stakeholder
residual add defense-strategy  --name "..." --body "..."   # brainstorming an argument for a specific audience
residual add defense-progress  --name "..." --body "..."   # history of how a pitch landed
residual add defense-pitch     --name "..." --body "..."   # the refined, reusable communication artifact

residual view --defense       # include defense/* alongside the main landscape
```

Use the `defense-walk` skill to rehearse how residuality artifacts and pitches will land with a specific outside audience, distinguishing `defense-persona` (simulated outsider) from the walk-time `persona` (project stakeholder).

## Verification + Git Hook

```bash
residual verify all           # outcomes, links, tags, and related integrity checks
residual generate hook        # install pre-commit hook to .git/hooks/
```

The pre-commit hook runs `residual verify all` before commits that touch `residual/` files. Verification policy (`super_strict`, `token_warn`, and related keys) lives in `residual/config.toml`. Commit subjects follow [Scoped Commits](https://scopedcommits.com/) — `<scope>: <description>` — with scopes drawn from your lexicon and component registry (or `general - …` when no project term fits), not Conventional Commit type prefixes like `feat:` or `fix:`.

## Codebase Tagging

```rust
// @component: skills-phases
// @stressor: skill-stub-burden, lexicon-alias-gap
// @purpose: fluent-metadata-capture
```

Tags are shortname-only (not IDs — `S-07` won't match, `skill-stub-burden` will). Comment syntax is detected per file type via [tokei](https://github.com/XAMPPRocky/tokei)'s language database, not a hand-maintained list — any language tokei recognizes works out of the box. Attractors aren't taggable; they describe system states, not code-adjacent detail.

```bash
residual tag scan     # find dangling tags + untagged forces
residual tag report   # map each tag to its file:line
```

Metadata-only tags are fine; tags in code without matching metadata are the case verification cares about. `residual verify all` warns (non-fatally) on any tag-shaped comment that doesn't resolve to a real stressor, purpose, or component.

## Nix / NixOS

```bash
nix develop           # enter devShell (cargo, rust-analyzer, cargo-watch, cargo-audit; residual on PATH)
nix build             # build the binary
```

Add to your NixOS flake:
```nix
inputs.residual.url = "github:mikenrafter/residual";
# Then: pkgs.residual or residual.packages.${system}.default
```

## Development

```
nix develop
cargo test
cargo watch -x check
cargo audit
```

Prototype layout and naming rules for the current architecture set are in [`ARCHITECTURE.md`](ARCHITECTURE.md).

## What is whose?

### From Residuality Theory (Barry O’Reilly)

These ideas are the core of the method. Learn them properly from the books linked in [Sources of inspiration](#sources-of-inspiration):

- **Stressors** — coherent narratives of how the wider business system moves; no probabilities required
- **Attractors** — recurring states a system returns to
- **Residues** — what remains after stress; the unit of architectural change
- **Naïve vs residual architecture** — start simple, then integrate residues
- **NKP matrix** — stressors × components; fusion/fission; criticality; residual index (Ri)
- **Walks** — iterative, multi-perspective exploration (e.g. stressor-walk)
- **FMEA / ATAM** — late validation layers as framed in the Residuality workflow (FMEA for technical failure modes; ATAM for stakeholder tradeoffs)

In the original framework, the force that drives residue work is the **stressor**. Purposes-as-forces are not part of that core.

### Added in this project (framework)

A small conceptual overlay on top of the theory — deliberately **scale-independent**. Forces apply to the whole hyperliminal system (the ordered software executing inside a disordered business/world context), not only to software features. That breadth is counterintuitive and hard; it is also what makes the results meaningful.

- **Purposes** — complements to stressors: what the system is *for*, at whatever scale you are walking (product, org, policy, hardware, code, …)
- **Forces** — generalization: a force is a purpose *or* a stressor, carrying a naïve change and checkable **outcomes**
- **Residue as force × component** — explicit mapping (including a whole-system residue when the surviving answer is not software)
- **Attractor ± states** — each attractor recorded with a positive state and a negative state, rather than a single valence label
- **Attractor pairings** — added atop the baseline theory: two attractors placed at opposite poles (north, south) of one labeled **dimension**, e.g. *machine capability relative to the operator*. Pairing is optional, each attractor belongs to at most one pairing, and a pole carries no valence (north is not "better"). When a force lands on a paired attractor, walks ask what pushes toward the opposite pole too, so the ledger does not lean toward whichever extreme feels most salient

### Added in this project (tooling, from other sources)

Programmatic and process pieces integrated so the method sticks in a real repo:

- **Lexicon** — shared vocabulary with alias-aware validation of outcomes
- **Git integration** — verify hooks and commit-message checks in [Scoped Commits](https://scopedcommits.com/) form: scope-first subjects tied to lexicon and components, with Conventional Commit type prefixes rejected
- **Code tagging** — `@stressor` / `@purpose` / `@component` markers linked to metadata, shortname-only, comment syntax detected per language via tokei
- **Naïve-draft phase** — agent skill that drafts a naïve architecture using **deep modules** ([APOSD](#sources-of-inspiration)) and **vertical slices**, then TDD-first scaffolding

## Sources of inspiration

| Source | Role in this project |
|---|---|
| [Residues and The Philosophy of Software Architecture](https://leanpub.com/b/residues) (Leanpub bundle by Barry M. O’Reilly) | Residuality Theory proper: stressors, attractors, residues, NKP, walks, Ri, criticality; FMEA/ATAM placement in the workflow |
| [A Philosophy of Software Design](https://stanford.edu/~ouster/cgi-bin/aposd.php) — John Ousterhout, Yaknyam Press ([2nd ed. on Amazon](https://www.amazon.com/Philosophy-Software-Design-2nd/dp/173210221X)) | Deep modules / information hiding informing the **naive-draft** skill |
| [Vertical Slice Architecture](https://www.jimmybogard.com/vertical-slice-architecture/) — Jimmy Bogard | Feature-shaped slices (maximize coupling in a slice) in **naive-draft** |
| [Scoped Commits](https://scopedcommits.com/) | Scope-first commit subjects (`<scope>: <description>`); this tool defines valid scopes from the lexicon and component registry and rejects generic Conventional Commit type prefixes (`feat:`, `fix:`, …) |
| SEI Architecture Tradeoff Analysis Method (ATAM) | Stakeholder tradeoff analysis skill (`atam`), as used after residual integration |
| Failure Mode and Effects Analysis (FMEA) | Technical failure-mode skill (`fmea`), as framed after residual integration in O’Reilly’s workflow |

Local digests of several of these live under `research/`.

## Research

Background reading is in `research/`:
- `nkp-residuality-theory.md` — NKP framework, verbatim definitions
- `aposd.md` — A Philosophy of Software Design key insights
- `vertical-slice-arch.md` — Vertical Slice Architecture synthesis
- `fmea-notes.md` — FMEA methodology notes
- `atam-notes.md` — ATAM methodology notes

## Probes and development evidence

A probe acts out a stressor to check the component mapping in `residues.csv`.
It records the matrix's prediction before the change, then compares that snapshot
with the components touched. Hits are predicted and touched; misses are touched
but not predicted; over-coupling is predicted but not touched. Comparisons show
these results before change cost. A walk's argument stands on its own.

Start with one blind run and one designed run for an important stressor. A blind
agent receives code and the stressor. A designed run requires a short design note
written before the change. Each run records its model and effort:

```bash
residual probe map --component storage --glob 'src/storage/**'
residual add probe --shortname outage-blind --stressor outage --system pilot \
  --model MODEL --effort high --git-ref probe/outage-blind \
  --break-condition "a queued request is lost"
residual add probe --shortname outage-designed --stressor outage --system pilot \
  --model MODEL --effort high --approach designed --design-note notes/outage-plan.md \
  --git-ref probe/outage-designed --break-condition "a queued request is lost"
residual update probe --shortname outage-blind --touched-path src/storage/db.rs \
  --verdict breaks --notes "lost the retry cursor"
residual probe compare outage
residual list probes --stressor outage --system pilot
```

Touch flags replace the touched observation. Omitted observations display `?`;
`--observed-empty` records a measured empty set. Designed runs may include a
reviewer's `--legibility "clear ownership" --legibility-score 4` (1–5).
Design-note references are stored without inspecting their contents or timestamps.

Path mappings live in `component_paths.csv`. Globs support `*` within a segment,
`**` across segments, and `?` for one character. All matching components count.
Unmapped paths remain visible. A module label needs no separate mapping when all
its touched paths map; otherwise it can use its own glob. Evidence lives in
`probes.csv`, keyed by shortname with a JSON cell. Both files follow inline or
Git-sidecar storage and session drift checks.

Real work that meets a stressor uses the same record with kind `encounter`:

```bash
residual add evidence --shortname outage-recovery --stressor outage --system design:split \
  --kind encounter --work-ref BASE..HEAD --development-style "build-loop structural" \
  --touched-component storage --verdict survives
residual evidence uncaptured --range BASE..HEAD
residual update evidence --shortname outage-recovery --superseded \
  --superseded-reason "replacement evidence"
```

An encounter stores a commit range, commit, or PR reference and its development
style; model and effort are optional. It is history and never ages out.
Comparisons lead with encounters, then designed runs, then blind runs within each
system. Verification reports unresolved mapping misses and possible hyperliminal
coupling at components linked to other stressors or to none. Updating the matrix
can resolve a miss without rewriting the original prediction.

`evidence uncaptured` lists commits naming a stressor shortname or a scoped force
ID emitted by `residual commit`, excluding commits covered by resolvable encounter
refs. It never creates records. Without `--range`, it examines the latest 256
commits. PR URLs are kept as references but cannot resolve local commits.

Import one complete observation from checkset or a flat counter object:

```bash
residual probe import change-cost.json --shortname outage-blind
```

```json
{"files_changed":7,"modules_touched":3,"signatures_changed":2,"owners_crossed":1,"tests_broken":0}
```

The five counters are optional nonnegative integers; null or omission means
absent. Each import replaces the previous observation, including counters,
paths, modules, signatures, and report provenance. Explicit zero is measured
zero; empty arrays are measured emptiness. A report must contain at least one
measured counter or evidence array. Negative, fractional, and string counters,
invalid paths, and unknown keys are rejected before writing.

The checkset envelope also accepts nullable string arrays `paths`, `modules`,
`signatures`, `owners`, and `unowned`, plus metadata `schema`, `repo`, `base`,
`head`, and `diff` (`"merge-base"`). Paths and modules use the component globs;
signature labels are retained. Owners are metadata, not component predictions.
Base and head are saved. A report head must match the probe's recorded commit or
current branch tip; use `--force` to acknowledge a mismatch.

Probes retain their commits under `refs/residual/probes/<shortname>` in the
current repository or `--repo PATH`. Generate the hooks in that repository so
pins follow branch updates and deletion retains the latest work:

```bash
residual generate hook
residual probe expire outage-blind --reason "the queue design was replaced"
residual probe prune                 # preview expired records and unresolved misses
residual probe prune --apply         # remove expired records and pins
residual remove probe --shortname outage-blind
```

The branch-delete hook warns with the actual pinned SHA. Set
`git config residual.probes.blockDelete true` to block live probe deletions.
Newly generated hooks block confirmed live deletions by default. Generate with
`residual generate hook --probe-delete-policy warn` to retain a warn default;
explicit `residual.probes.blockDelete=true|false` Git configuration takes priority.
A block explanation starts with `residual:`. The hook shares the common Git directory across worktrees, chains existing hooks, and
allows Git operations through if residual or its index is unavailable. Empty
indexes and unrelated updates do not start residual. Generated commit hooks skip
vocabulary and outcome checks on recorded probe branches and the default
`probe/` prefix; metadata and write-authorization guards still run. Configure
`[probes] branch_prefix = "trial/"` or an empty prefix to disable prefix matching.
Regenerate hooks after upgrading.

`--system-ref REF` tracks the system being tested. By default it uses the source
branch, preferring the configured `[probes] system_ref` and main/master when
recording from a probe branch. Each probe snapshots its base and component globs.
Relevant changes give `code-changed` staleness with paths; missing snapshot
coverage shows `not tracked`. Adding a glob later does not claim the old run
tracked that component. Age separately gives `aged` staleness with its limit.
Choose `[probes] max_age_days = 30` as the project default or override it per run.
`--expires YYYY-MM-DD` expires at the start of that local date. Manual expiry
records a reason. Pins remain until explicit removal or pruning; prune refuses
unresolved misses unless `--force` acknowledges them.

`residual probe suggest --system pilot --max 2` recommends specific stressors
with ranking inputs: no evidence (100), all expired (90), stale or unavailable
(80), or approaching expiry (70), plus 20 per unresolved component, another 40
per encounter miss, and 1 per predicted component and connected attractor.
Ties sort by stressor and system. A measured encounter satisfies its stressor
unless it leaves unresolved misses; pending encounters do not. Set
`[probes] default_system = "pilot"` for new ledgers. Completed walks print up to
two suggestions without blocking the walk record.

Checkset reports retain `unparsed` entries (file, revision, and reason). Nonempty
entries show “signatures incomplete” in comparisons and verification. Reports
with schema or paths but no head warn that provenance was not checked. Unowned
files remain visible beside the ownership measurement. Encounter imports check
head against the resolved end of `--work-ref`.

A branch deletion or rename keeps its probe commit pinned. With the default
block policy, rename a branch in one step:

```sh
residual probe rename wake-blind probe/wake-renamed
```

If the destination is absent, this atomically moves the current probe branch
and preserves checked-out HEADs. If the destination exists, it reattaches the
evidence. Git's ordinary `branch -m` emits a delete-only transaction, so the
hook cannot distinguish that operation from deletion and blocks it. An explicit
manual alternative is `git -c residual.probes.blockDelete=false branch -m OLD NEW`
followed by `residual probe rename PROBE NEW`.
The CLI rename preserves the branch tip and checked-out HEADs, but does not
carry the source reflog or upstream tracking configuration to the new name.
Each probe index-lock step waits up to five seconds. A moving rename can take
two bounded waits: its committed hook update and subsequent CLI synchronization.
Prepared hooks remain nonblocking. After the bound,
an amend may succeed without updating its pin: recover with
`residual probe rename PROBE BRANCH --force`. A rename may already have moved
the branch and HEAD; re-run the printed rename command to finish its index update.
`RESIDUAL_PROBE_RENAME` is internal to the CLI's child Git transaction; do not
set it manually, as doing so bypasses the matching branch-delete protection.

The hook reconnects a live detached probe when its original name is recreated
at the pin, or when a newly created branch under the configured probe prefix
advances from uniquely retained probe work distinct from the source-system base.
A shared initial commit alone requires explicit reattachment. Existing branches,
system refs, and default branches cannot acquire a detached probe identity.
Every automatic reattachment is announced. Expired and pruned probes neither
follow branch updates nor exempt commits from verification. When several live
probes share that commit, choose explicitly with
`residual probe rename PROBE NEW-REF`. This command also handles a rename with
no later commit, and supports packed branches too. Other delete/create ref
transactions reconnect eligible probe refs only when Git exposes the matching
pair to the hook; otherwise use the CLI command. Hook updates live in the common Git index;
ledger ref edits are deferred until an authorized residual mutation. A reused
branch name cannot replace a pin with an unrelated tip. Explicit reassignment
also requires ancestry and refuses protected refs unless `--force` acknowledges
its printed consequence. Protected refs retain commit verification.
Generated hooks use `/bin/sh`, resolve Git paths at runtime, and ignore loose-ref
pruning during packing or garbage collection. A corrupt index diagnostic names
the file: restore its backup, or remove it and re-save every affected ledger's
probes with `residual update probe --shortname NAME`.

## License

MIT
