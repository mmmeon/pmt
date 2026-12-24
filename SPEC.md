# pmt — prompt variants for agent harnesses

## Goal

Keep prompts as bare, shareable markdown and generate harness-specific files
from them: one prompt × several model/effort combinations → one agent file per
combination. Claude Code is the main target; pi (the pi coding agent) is a
second one, for subagents on non-Claude models that Claude Code launches through
a wrapper (see pi adapter). Codex, opencode and Kilo get subagents of their own,
used from inside those harnesses.

## Non-goals (v1)

- Syncing files between harnesses or machines (rulesync, Skillshare do that).
  pmt copies nothing: its inputs travel by git and each machine builds its own
  outputs (see Machines).
- Choosing model/effort at call time (subagent-tuner does that).
- Includes or shared fragments between prompts.
- Multi-file skills (`references/`, scripts). Single-file prompts only.
- Aliases: one output file per variant, never two names for the same one.

## Layout

The tool and its inputs are separate. The tool is this repository; the inputs
are one directory, kept wherever the user keeps configuration:

```
<inputs>/
  prompts/          # bare markdown, no frontmatter
    general.md
    research.md
  manifest.toml     # personal: what to build from which prompt, and how
```

pmt finds the inputs directory in this order:

1. `-C DIR`, when given;
2. the current directory, if it has a `manifest.toml`;
3. `$XDG_CONFIG_HOME/pmt` (`~/.config/pmt` when the variable is unset or empty).

With none of these it refuses, naming where it looked.

`prompts/` must stand alone: copying it to someone else gives them every prompt
with nothing Claude-specific in it. Everything harness-specific lives in
`manifest.toml` or in the adapters. A prompt that is personal (hostnames,
addresses) is still bare markdown; whether the directory is shared is the
user's choice, not something pmt knows.

## Prompts

- One file per prompt; the file stem is the prompt id (`research.md` → `research`).
- Plain markdown. A file starting with `---` is an error, to keep frontmatter out.
- A prompt with no manifest entry is ignored, and `pmt list` reports it as unused.

## Manifest

TOML 1.1, so an inline table may span lines, as the variants below do.

```toml
[targets.claude]
out = "~/.claude"            # root; adapters write agents/, skills/ and rules/ under it

[targets.pi]
out = "~/.local/state/pi-home/.pi/agent"   # only needed when a variant uses harness = "pi"

[targets.codex]              # likewise for codex, opencode and kilo
out = "~/.local/state/pmt/codex"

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
  { harness = "pi", effort = "high", name = "free-research",
    when = "Questions whose sources may leave the machine.",
    pi = { model = "opencode/big-pickle", tools = "read,grep,find,ls" } },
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
| `<harness>` table | no | Passthrough keys for that harness only, applied to the entry's variants of that harness |

A variant is either the shorthand string `"model:effort"` (either half may be
`inherit`) or a table:

| Key | Required | Meaning |
|---|---|---|
| `harness` | no | `claude` (default), `pi`, `codex`, `opencode` or `kilo`: the one target this variant renders for |
| `model` | no | `fable`, `opus`, `sonnet`, `haiku` or `inherit` (default). Claude only: any other variant names its model in `<harness>.model`, and a family name here is an error |
| `effort` | no | `low`, `medium`, `high`, `xhigh`, `max` or `inherit` (default) |
| `name` | not for `claude` | Output name; replaces the generated one. Required for every other harness |
| `when` | no | When to use this variant; added to its description |
| `<harness>` table | no | Passthrough for this variant only; overrides the entry's. Only the variant's own harness; another harness's table is an error |

The shorthand string is always a Claude variant. A variant whose `harness` has
no `[targets.<harness>]` table is an error naming the entry (for `claude`,
`--out` stands in for the table, as before). Two targets with the same `out` are
an error: each would prune the other's files.

Unknown keys, models and efforts are errors, not warnings. An error names the
entry it is in, and nothing is written when there is one.

Passthrough values are strings, booleans or integers. Anything else (a list, a
table) is an error: frontmatter is written flat.

### Neutral vocabulary

Model values are Claude family names, used by the Claude adapter only. The other
adapters take that harness's own model id from passthrough (`pi.model`,
`codex.model`, …) instead (see Neutral model tiers under Possible extensions).
Effort values are the Claude effort levels; each adapter writes them under its
harness's name for them (pi's `thinking`, Codex's `model_reasoning_effort`,
opencode's and Kilo's model variant).

## Naming

- Default output name: `<prompt>-<model>-<effort>`, leaving out `inherit` parts
  (`research-sonnet-medium`, `general-opus`, `general`).
- `name` replaces the default name entirely. No alias file is written.
- Only Claude variants have a generated name; for the others `name` is required. A pi model id
  (`openrouter/nvidia/nemotron-3-ultra-550b-a55b:free`) makes a poor file name,
  and the name is what the orchestrator types after `pi-run`.
- A name is letters, digits, `-` and `_`, starting with a letter or digit, since
  it becomes a file name.
- Two variants resolving to the same name is an error, across harnesses too, so
  a name in the routing file means one thing.
- `pmt list` always shows the mapping (`comprehensive-research = research × opus/xhigh`),
  so descriptive names stay traceable.

## Description

Each output's description is composed as:

```
<description> Use when: <when>. Model: <model>, effort: <effort>.
```

Omitted parts are left out. This is what the main agent reads when choosing a
subagent, so the `when` line is how cheaper variants get picked. A pi variant
ends with `Model: <pi.model>, thinking: <effort>.` instead; Codex, opencode and
Kilo variants use the Claude wording with their own model id.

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

## pi adapter

| kind | Output | Frontmatter |
|---|---|---|
| agent | `<out>/agents/<name>.md` | `name`, `description`, `model`, `fallback`, `thinking`, `tools`, `scope` |
| skill | — | error: not supported by the pi target |

- pi's subagent extension reads this file. Claude Code launches it through a
  sandboxed wrapper, `pi-run <name> "<task>"`, not through its Agent tool.
- Keys are written in the fixed order above and nothing else. `name` and
  `description` are built as for Claude agents; `model`, `fallback`, `tools`
  and `scope` come from passthrough; `thinking` is the variant's `effort`
  (pi takes off, minimal, low, medium, high, xhigh, max, so every pmt effort
  maps 1:1), and `inherit` leaves it out.
- Passthrough keys under `pi` are a closed list, and an unknown one is an
  error rather than a warning. All are strings:

  | Key | Required | Meaning |
  |---|---|---|
  | `model` | yes | pi `provider/model-id`, e.g. `opencode/big-pickle` |
  | `fallback` | no | Comma-separated `provider/model-id` list (a string, since passthrough values can't be lists) |
  | `tools` | no | Comma-separated pi tool names, e.g. `read,grep,find,ls` |
  | `scope` | no | `public` only for now; written explicitly, `public` when omitted |

- Same marker, ownership and pruning as the Claude adapter, applied under the pi
  root.

Example output:

```
---
# generated by pmt from prompts/research.md — do not edit
name: free-research
description: "Researches a question across sources and reports findings with citations. Use when: Questions whose sources may leave the machine. Model: opencode/big-pickle, thinking: high."
model: opencode/big-pickle
thinking: high
tools: read,grep,find,ls
scope: public
---

<prompt body>
```

## Codex adapter

| kind | Output | Keys |
|---|---|---|
| agent | `<out>/agents/<name>.toml` | `name`, `description`, `model`, `model_reasoning_effort`, `model_reasoning_summary`, `model_verbosity`, `developer_instructions` |
| skill | — | error: not supported by the codex target |

Checked against Codex 0.180.0 (source, docs and a run).

- Codex loads every `.toml` under `$CODEX_HOME/agents/` (`~/.codex/agents/`) as a
  subagent role, which the main agent picks by name when it spawns one. The
  prompt is `developer_instructions`; the marker is a comment on the first line.
- `effort` is `model_reasoning_effort`. Codex takes all five levels under the same
  names. A model or effort that is left out is inherited from the parent session.
- Passthrough keys under `codex` are a closed list, all optional strings: `model`,
  `model_reasoning_summary` and `model_verbosity`. A role file parses as a whole
  Codex config, but Codex applies only model settings and features being switched
  off, and drops the rest without a word. In particular **a role can't be made
  read-only**: `sandbox_mode` in it does nothing, so pmt refuses the key. The
  parent session's sandbox and approvals always apply.
- An empty prompt is an error, since Codex skips a role with no instructions.

## opencode and Kilo adapter

One adapter serves both, since Kilo is an opencode fork.

| kind | Output | Frontmatter |
|---|---|---|
| agent | `<out>/agents/<name>.md` | `name`, `description`, `mode`, `model`, permissions |
| skill | — | error: not supported by these targets |

Checked against opencode 2.6.7 and Kilo 7.11.2 (source, docs and a run).

- Both load `agents/**/*.md` from their config folder (`~/.config/opencode/`,
  `~/.config/kilo/`), with the body as the system prompt.
- They differ in two fields. opencode 2 has new ones and asks new files not to use
  the old; Kilo reads only the old:

  | | opencode | Kilo |
  |---|---|---|
  | `effort` | `model: <model>#<effort>` | `model: <model>` and `variant: <effort>` |
  | `tools` | `permissions:`, a list of action, resource and effect | `permission:`, a map |

- Passthrough keys under `opencode` or `kilo` are a closed list of optional strings:

  | Key | Meaning |
  |---|---|
  | `model` | `provider/model-id`, e.g. `opencode/big-pickle`; inherited from the parent session when left out |
  | `mode` | `subagent` (default), `primary` or `all`. Always written, since the two harnesses default differently |
  | `tools` | Comma-separated tool names: everything else is denied. All tools when left out |

- `effort` needs `model`: a reasoning variant belongs to one model. Which variants a
  model has is not something pmt can check. With one it lacks, opencode fails the
  subagent's run and Kilo ignores it.
- `tools` takes each harness's own permission names. The shell is `shell` in
  opencode and `bash` in Kilo, starting a subagent is `subagent` and `task`, and
  `edit` covers every file change in both. The other harness's name, or `write` or
  `patch`, is an error, since it would match nothing.
- An allowlist keeps two of their defaults: reading a `.env` file asks, and so does
  touching anything outside the project unless `external_directory` is listed.
- Kilo replaces `{env:NAME}` and `{file:path}` in an agent's prompt with their
  values, so a prompt built for Kilo should not contain either.

## Mounting outputs into a jail

Each of these adapters writes only to `<out>/agents/`, so a harness running with an
empty config folder needs one read-only mount to get its agents:

| Harness | Mount | At |
|---|---|---|
| Codex | `<out>/agents` | `$CODEX_HOME/agents` |
| opencode | `<out>/agents` | `~/.config/opencode/agents` |
| Kilo | `<out>/agents` | `~/.config/kilo/agents` |

Use an `out` that the jail can't write and that holds nothing else, such as
`~/.local/state/pmt/<harness>`. `agents/` first exists after a build with at least
one variant for that harness, and stays when its last file is pruned.

## Routing rules file

The agent listing already carries every variant's name, model/effort and
`when`, so the routing file holds only what the listing can't: which variant
to use by default, which to step to, and which built-in to avoid.

- Written to `<out>/rules/pmt-routing.md`. Claude Code loads user-level rules
  from `~/.claude/rules/` in every session, like `~/.claude/CLAUDE.md`, so pmt
  never edits a hand-written file. (Checked on Claude Code 2.1.328: a fresh
  session has the routing text in its context.)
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
    - `free-research` (pi, run with `pi-run free-research "<task>"`): Questions whose sources may leave the machine.
  ```
- Sub-items are the entry's other variants that have a `when`, ordered from
  cheapest to most expensive (model `haiku` < `sonnet` < `opus` < `fable`, then
  effort; an inherited model or effort sorts last, since its cost isn't known).
  Variants without `when` are left out; they're still in the agent listing.
- pi variants of a role are listed the same way, marked
  `` (pi, run with `pi-run <name> "<task>"`)`` since they are not Agent-tool
  subagents. Their model has no place on the Claude cost scale, so they sort
  after the Claude variants. A pi variant can't be a role's `default` (error).
  With no pi variants the file is the same as before pi existed.
- Codex, opencode and Kilo variants are left out, and can't be a role's `default`
  either: Claude Code can't start another harness's subagent. Those harnesses show
  their main agent each description, `when` included. They get no routing text.
- With no entries using `default`, the file isn't written (and an existing
  generated one is pruned).
- `pmt list` prints the routing text after the output table, so it stays
  visible without opening the file.

## Ownership and pruning

- Every generated file carries a marker: a YAML comment opening the frontmatter
  (`# generated by pmt from prompts/<id>.md — do not edit`) for agents and
  skills, the same comment on the first line of a Codex TOML file, or an HTML
  comment on the first line for the routing rules file.
  Claude Code loads an agent whose frontmatter opens with the comment.
- `pmt build` deletes files that carry the marker but aren't in the current output
  (a removed variant or prompt).
- Files without the marker are never written, overwritten or deleted. If an
  output path holds an unmarked file, `build` stops with an error naming it and
  writes nothing at all. Hand-written agents and skills live beside generated
  ones this way.
- Pruning a skill removes its `SKILL.md`, and its directory only if that was
  all the directory held.
- A file whose content is already right is not rewritten.

## Commands

| Command | Does |
|---|---|
| `pmt build` | Write all outputs and prune stale ones. Prints how many were written, left unchanged and pruned. |
| `pmt check` | Exit non-zero if output on disk differs from what `build` would write, or if a check below fails. Reports each file as missing, differing, stale, or an unmarked file in the way. Writes nothing. For a git hook. |
| `pmt list` | One row per output: name, prompt, model, effort, kind, target, description size in approx. tokens (chars / 4), and a total of what loads into a Claude Code session (Claude descriptions and the routing file). Also lists prompts with no manifest entry, then the routing text. |

Options, on every command:

- `-C DIR` names the inputs directory (see Layout).
- `--out DIR` overrides the target roots, for tests and dry runs: the Claude
  root becomes `DIR`, and every other declared target `DIR/<harness>` (the pi
  root is `DIR/pi`).

`build` and `check` cover every target that has a root: `[targets.claude]` (or
`--out`), and each other declared `[targets.<harness>]`, even one no variant uses
any more, so its stale files are pruned. An unmarked file in the way under any
root stops the build before anything is written.

### Checks (`check`, also run by `build`)

- Manifest and prompts parse; all ids resolve.
- No name collisions; no unmarked files in the way.
- Passthrough keys are checked against the adapter's list of known frontmatter
  fields and warn when unknown: Claude Code ignores unknown agent fields
  silently, so a typo (`maxturns`) would otherwise do nothing. For the other
  harnesses the list is short and fixed, and an unknown key is an error.
- pi variants: `name` and `pi.model` are present, `model` is absent or
  `inherit`, `pi.scope` is `public`, the kind is `agent`, the entry's `default`
  is not one of them, and `[targets.pi]` exists. Codex, opencode and Kilo variants
  likewise, except that their model is optional; see each adapter for its own.
- Skill `description` + `when_to_use` must fit Claude Code's 1,536-character
  listing cap.
- `default` names an output of the same entry; `replaces` is a known built-in
  agent; `default`/`replaces` on a skill entry is an error.
- Agent references in skills: scan `<out>/skills/**/SKILL.md` for
  `subagent_type="<name>"` and warn when `<name>` is not a generated agent, a
  built-in (`claude`, `general-purpose`, `Explore`, `Plan`, `claude-code-guide`,
  `statusline-setup`) or a hand-written agent already in `<out>/agents/`. A
  name with a colon is a plugin's agent and is skipped.

## Implementation notes

- Rust, one binary, installed with `cargo install --path .` and run from
  cargo's bin directory.
- Dependencies: `toml` (1.x, for TOML 1.1; `preserve_order`, since the routing
  file follows manifest order) and `clap`. The manifest is walked by hand
  rather than deserialized, so an unknown key is an error that names its entry;
  that leaves no use for `serde`.
- YAML frontmatter is written by hand (flat key/value only) to avoid a YAML
  crate. A value is written plain where that is unambiguous and double-quoted
  otherwise.
- Adapters behind a small trait, so a second harness is one new module:
  `render(&Entry, &Variant, body) -> Result<Vec<Output>, String>` for the files,
  and `lint(&Entry, &Variant) -> Vec<String>` for warnings. `src/claude.rs`
  holds the trait and the Claude adapter, `src/pi.rs` the pi adapter,
  `src/codex.rs` the Codex one and `src/opencode.rs` the one for opencode and
  Kilo; each variant goes to the adapter its `harness` names.
- Output is deterministic: generated keys in a fixed order (`name`,
  `description`, `when_to_use`, `model`, `effort`), then passthrough keys
  sorted. `check` is a plain comparison.
- Tests are end to end (`tests/flow.rs`): a scratch inputs directory and a
  scratch target root, driven through the binary via `-C` and `--out`; never
  the real `~/.claude`.

## Machines

pmt has no sync of its own. Three things exist. Two travel by git, and the
outputs are built in place:

| Piece | Where | Reaches another machine by |
|---|---|---|
| The tool | this repository | clone, `cargo install --path .` |
| The inputs | `~/.config/pmt`, from a dotfiles repository | `git pull` |
| The outputs | the target root on each machine | `pmt build` there |

- Outputs are never committed or copied between machines: the marker and
  pruning assume pmt wrote them locally. A generated file kept in a dotfiles
  package and linked into the target root still carries the marker, so the next
  `build` would rewrite it through the link or prune the link.
- With the inputs in a stow-managed dotfiles package (`<package>/.config/pmt/`),
  a `post-merge` hook running `pmt build` makes a pull the whole sync, and
  `pmt check` in a `pre-commit` or session-start hook catches a machine that
  hasn't rebuilt.
- One manifest serves every machine. A session's default model and effort are
  the harness's own settings, not pmt's. A per-host overlay is not built and
  isn't needed until two machines want different variants.
- Hand-written agents and skills are synced however the user likes (stow links
  work); pmt ignores them because they are unmarked.

## In use

1. `reviewer`: `reviewer` (opus, high) as the default, and `quick-review`
   (sonnet, medium) for small diffs. Passthrough `tools` makes both read-only.
2. `fixer`: `fixer` (sonnet, medium) as the default, and the generated name
   `fixer-haiku-low` for one-file mechanical edits.
3. `researcher`: `quick-research` (sonnet, low) as the default and
   `comprehensive-research` (opus, high). Passthrough `tools` leaves out the
   harness's page-fetch tool, so workers read through the `page` command.
4. `report-writer` (opus, medium): writes one report from the workers' notes.
5. `research`, a skill with no model or effort: the coordinator that splits a
   question, briefs the workers and the writer, and reports back. It replaces
   the synced `deep-research` skill, which is Claude-only, spawns
   `general-purpose` agents on the session's model, and cannot be edited in
   place. The three prompts are bare markdown and name the agents by role, so
   another harness's adapter can generate the same set.
6. `reviewer`, `fixer` and `researcher` set `default`, so the routing rules file
   names them. None sets `replaces`: no built-in does their job.
7. `general` (sonnet, medium, with `general-haiku-low` and
   `general-opus-medium`): takes one self-contained task from another agent.
   It sets `default` and is the one entry that sets `replaces`
   (`general-purpose`). When to delegate is a hand-written section in
   `~/.claude/CLAUDE.md`; the routing file only says which agent.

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

### Model and effort pairs

The effort levels a model accepts depend on the model. `check` could refuse a
pair the model doesn't support, which would otherwise fail quietly at run time.
Not built: it needs a table of which levels each model takes, kept current.

### Per-host overlay

`manifest.<hostname>.toml` merged over `manifest.toml`, for a machine that wants
different variants. See Machines for why it isn't needed yet.

### Neutral model tiers

The other adapters take explicit model ids for now, and a variant for one has a
`harness` of its own rather than sharing a model name with a Claude variant.
Tier aliases (`large`/`mid`/`small`, or intent names like `fast`/`balanced`/
`deep`) could later map to a model per target, so one variant renders for
several harnesses, without breaking existing manifests. Not needed while each
free model is picked by hand.
