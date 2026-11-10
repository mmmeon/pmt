# pmt — prompt variants for agent harnesses

## Goal

Keep prompts as bare, shareable markdown and generate harness-specific files
from them: one prompt × several model/effort combinations → one agent file per
combination. Claude Code is the only target in v1; the design leaves room for
other harnesses.

## Non-goals (v1)

- Syncing files between harnesses or machines (rulesync, Skillshare do that).
- Choosing model/effort at call time (subagent-tuner does that).
- Includes or shared fragments between prompts.
- Multi-file skills (`references/`, scripts). Single-file prompts only.
- Aliases: one output file per variant, never two names for the same one.

## Layout

```
pmt/
  prompts/          # shareable: bare markdown, no frontmatter
    general.md
    research.md
  manifest.toml     # personal: what to build from which prompt, and how
  src/              # Rust: manifest parsing, variant expansion, adapters
```

`prompts/` must stand alone: copying it to someone else gives them every prompt
with nothing Claude-specific in it. Everything harness-specific lives in
`manifest.toml` or in the adapters.

## Prompts

- One file per prompt; the file stem is the prompt id (`research.md` → `research`).
- Plain markdown. A file starting with `---` is an error, to keep frontmatter out.
- A prompt with no manifest entry is ignored, and `pmt list` reports it as unused.

## Manifest

```toml
[targets.claude]
out = "~/.claude"            # root; adapters write agents/, skills/ and rules/ under it

[general]
kind        = "agent"        # agent | skill
description = "General-purpose agent for research, code search and multi-step tasks."
variants    = ["sonnet:medium", "sonnet:low", "haiku:low"]
default     = "general-sonnet-medium"   # routing rules file, see below
replaces    = "general-purpose"

[research]
kind        = "agent"
description = "Researches a question across sources and reports findings with citations."
default     = "quick-research"
variants = [
  { model = "opus",   effort = "xhigh", name = "comprehensive-research",
    when = "Open-ended questions where missing something is costly." },
  { model = "sonnet", effort = "low",   name = "quick-research",
    when = "Fact lookups and narrow questions." },
  "sonnet:medium",
]

[research.claude]            # passthrough: merged into frontmatter as is
tools = "Read, Grep, Glob, Bash, WebSearch, WebFetch"
```

### Fields

| Field | Required | Meaning |
|---|---|---|
| `kind` | yes | `agent` or `skill`; decides the output path |
| `description` | yes | Neutral description, shared by all variants |
| `variants` | no | List of variants; omitted means one variant with no model/effort (inherits the session's) |
| `prompt` | no | Prompt id, if different from the table key (lets two entries share one prompt) |
| `default` | no | Output name to use for this role unless there's a reason not to; puts the role in the routing rules file (agents only) |
| `replaces` | no | Built-in agent this role should be used instead of (`general-purpose`, `Explore`, `Plan`); needs `default` |
| `<harness>` table | no | Passthrough keys for that harness only |

A variant is either the shorthand string `"model:effort"` (either half may be
`inherit`) or a table:

| Key | Required | Meaning |
|---|---|---|
| `model` | no | `fable`, `opus`, `sonnet`, `haiku` or `inherit` (default) |
| `effort` | no | `low`, `medium`, `high`, `xhigh`, `max` or `inherit` (default) |
| `name` | no | Output name; replaces the generated one |
| `when` | no | When to use this variant; added to its description |
| `<harness>` table | no | Passthrough for this variant only; overrides the entry's |

Unknown keys, models and efforts are errors, not warnings.

### Neutral vocabulary

Model values are Claude family names. Each adapter maps them to its own model
IDs, and a harness without a family errors. Effort values are the Claude effort
levels; an adapter for a harness without effort drops it and warns.

## Naming

- Default output name: `<prompt>-<model>-<effort>`, leaving out `inherit` parts
  (`research-sonnet-medium`, `general-opus`, `general`).
- `name` replaces the default name entirely. No alias file is written.
- Two variants resolving to the same name is an error.
- `pmt list` always shows the mapping (`comprehensive-research = research × opus/xhigh`),
  so descriptive names stay traceable.

## Description

Each output's description is composed as:

```
<description> Use when: <when>. Model: <model>, effort: <effort>.
```

Omitted parts are left out. This is what the main agent reads when choosing a
subagent, so the `when` line is how cheaper variants get picked.

For skills, `when` goes into the separate `when_to_use` field instead of being
appended (Claude Code appends it to the listing itself).

## Claude adapter

| kind | Output | Frontmatter |
|---|---|---|
| agent | `<out>/agents/<name>.md` | `name`, `description`, `model`, `effort`, passthrough |
| skill | `<out>/skills/<name>/SKILL.md` | `name`, `description`, `when_to_use`, `model`, `effort`, passthrough |

- `inherit` means the key is left out.
- No `command` kind: Claude Code has merged commands into skills
  (`commands/<name>.md` is the older format of the same thing).
- Skill variants work, with different meaning depending on `context`
  (set through passthrough):
  - without `context: fork`, `model`/`effort` apply to the main session for the
    rest of the turn that invoked the skill;
  - with `context: fork` (and optionally `agent`), they apply to the forked
    subagent that runs the skill.
- Passthrough values are written as given; precedence is variant table > entry table > generated keys.
  Overriding `name` or `description` through passthrough is an error.

### Routing rules file

The agent listing already carries every variant's name, model/effort and
`when`, so the routing file holds only what the listing can't: which variant
to use by default, which to step to, and which built-in to avoid.

- Written to `<out>/rules/pmt-routing.md`. Claude Code loads user-level rules
  from `~/.claude/rules/` in every session, like `~/.claude/CLAUDE.md`, so pmt
  never edits a hand-written file.
- It's an ordinary generated output: same marker, pruning and `check` as agents.
  The marker is an HTML comment on the first line (rules need no frontmatter);
  Claude Code strips block-level HTML comments before loading, so it costs no
  context.
- Only agent entries with `default` appear, in manifest order. Format:
  ```markdown
  <!-- generated by pmt from manifest.toml — do not edit -->
  When delegating, use these agents instead of the built-in ones:
  - general: `general-sonnet-medium` by default (instead of `general-purpose`).
    - `general-haiku-low`: <when>
  - research: `quick-research` by default.
    - `comprehensive-research`: Open-ended questions where missing something is costly.
  ```
- Sub-items are the entry's other variants that have a `when`, ordered from
  cheapest to most expensive (model `haiku` < `sonnet` < `opus` < `fable`, then
  effort). Variants without `when` are left out; they're still in the agent
  listing.
- With no entries using `default`, the file isn't written (and an existing
  generated one is pruned).
- `pmt list` prints the routing text after the output table, so it stays
  visible without opening the file.

## Ownership and pruning

- Every generated file carries a marker: a YAML comment opening the frontmatter
  (`# generated by pmt from prompts/<id>.md — do not edit`) for agents and
  skills, or an HTML comment on the first line for the routing rules file.
- `pmt build` deletes files that carry the marker but aren't in the current output
  (a removed variant or prompt).
- Files without the marker are never written, overwritten or deleted. If an
  output path holds an unmarked file, `build` stops with an error naming it.
## Commands

| Command | Does |
|---|---|
| `pmt build [--out DIR]` | Write all outputs and prune stale ones. `--out` overrides the target root (for tests and dry runs). |
| `pmt check` | Exit non-zero if output on disk differs from what `build` would write, or if a check below fails. Writes nothing. For a git hook. |
| `pmt list` | One row per output: name, prompt, model, effort, kind, description size in approx. tokens (chars / 4), and a total. Also lists prompts with no manifest entry. |

### Checks (`check`, also run by `build`)

- Manifest and prompts parse; all ids resolve.
- No name collisions; no unmarked files in the way.
- Passthrough keys are checked against the adapter's list of known frontmatter
  fields and warn when unknown: Claude Code ignores unknown agent fields
  silently, so a typo (`maxturns`) would otherwise do nothing.
- Skill `description` + `when_to_use` must fit Claude Code's 1,536-character
  listing cap.
- `default` names an output of the same entry; `replaces` is a known built-in
  agent; `default`/`replaces` on a skill entry is an error.
- Agent references in skills: scan `<out>/skills/**/SKILL.md` for
  `subagent_type="<name>"` and warn when `<name>` is neither generated nor
  built in (`general-purpose`, `Explore`, `Plan`, …).

## Implementation notes

- Rust, one binary. Dependencies: `serde`, `toml`, `clap`; YAML frontmatter is
  written by hand (flat key/value only) to avoid a YAML crate.
- Adapters behind a small trait (`fn render(&Entry, &Variant) -> Vec<Output>`), so
  a second harness is one new module.
- Output is deterministic (sorted keys, stable order) so `check` is a plain
  comparison.
- Tests use synthetic fixtures in a temp dir via `--out`; never the real
  `~/.claude`.

## First use

1. `general` with `sonnet:medium`, `sonnet:low` and `haiku:low`, plus an `opus:high`
   variant named for hard work.
2. Set `default`/`replaces` on `general`, so the generated routing rules file
   points at the variants instead of `general-purpose`.
3. Point the `deep-research` skill at a generated research variant. It's a
   synced skill, so this is a local copy, not output of `pmt`.

## Possible extensions

### Budget scale

An optional shorthand next to `model:effort`: a variant gives one number for
how much the task is worth spending on, and each adapter maps every level to a
(model, effort) pair.

```toml
[targets.claude.budget]
1 = "haiku:low"
2 = "sonnet:low"
3 = "sonnet:medium"
4 = "opus:medium"
5 = "opus:high"
6 = "opus:xhigh"

[research]
variants = [3, { budget = 6, name = "comprehensive-research" }]
```

- For: prompts state only what a task is worth; re-tuning the ladder when a new
  model ships updates every variant at once; routing order comes for free.
- Against: combinations not on the ladder can't be expressed through it, and
  numbers read worse than `"sonnet:medium"`.
- Both forms coexist: `model`/`effort` stays the primary way; a variant uses one
  or the other, never both.

### Neutral model tiers

If a non-Claude adapter is added, it can accept tier aliases (`large`/`mid`/
`small`, or intent names like `fast`/`balanced`/`deep`) next to the family names,
without breaking existing manifests. Not needed while Claude Code is the only
target.
