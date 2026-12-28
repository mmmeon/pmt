# pmt

Generates agent and skill files for coding agents from plain markdown prompts and one manifest.

Write a prompt once, list the model and effort combinations you want, and pmt writes one agent file
per combination. For Claude Code it also writes a rules file that says which variant to use by
default. Prompts have no frontmatter and nothing harness-specific in them; that all lives in
`manifest.toml`.

```toml
[targets.claude]
out = "~/.claude"

[reviewer]                  # uses prompts/reviewer.md
kind        = "agent"
description = "Read-only review of a change or a plan. Reports findings, never edits."
default     = "reviewer"
variants = [
  { model = "opus",   effort = "high",   name = "reviewer" },
  { model = "sonnet", effort = "medium", name = "quick-review",
    when = "A small diff or a single file." },
]
```

This gives `~/.claude/agents/reviewer.md`, `~/.claude/agents/quick-review.md` and
`~/.claude/rules/pmt-routing.md`.

## Install

pmt is not on crates.io; the `pmt` crate there is an unrelated project. With Rust 1.85 or later:

```
cargo install --locked --git https://github.com/mmmeon/pmt
```

Or, from a clone, `cargo install --locked --path .`.

It is developed and tested on Linux.

## Try it

[example/](example/) is a small working setup. From a clone of this repository, with `--out` sending
the files somewhere harmless:

```
pmt -C example list
pmt -C example build --out /tmp/pmt-demo
```

To start your own, copy it to `~/.config/pmt`, edit it, and run `pmt build`.

## Commands

| Command | Does |
|---|---|
| `pmt build` | Writes all outputs and deletes generated files that are no longer in the manifest |
| `pmt check` | Exits non-zero if the outputs are out of date; writes nothing |
| `pmt list` | Shows the outputs, their approximate size in tokens, unused prompts and the routing text |

- `-C DIR` names the directory with `manifest.toml` and `prompts/`. Without it, pmt uses the current
  directory if it has a `manifest.toml`, then `$XDG_CONFIG_HOME/pmt` (`~/.config/pmt`).
- `--out DIR` replaces the target roots: Claude at `DIR`, every other target at `DIR/<harness>`.

Every generated file carries a marker. pmt only overwrites or deletes files that have it, so
hand-written agents and skills can sit beside generated ones. If a hand-written file is where an
output should go, `build` stops and writes nothing.

## Harnesses

| `harness` | Writes | Notes |
|---|---|---|
| `claude` (default) | agents, skills, routing rules | |
| `codex` | agents | |
| `opencode`, `kilo` | agents | |
| `pi` | agents | Needs a pi subagent extension that reads these files. The routing rules tell Claude Code to launch them with `pi-run <name> "<task>"`, a wrapper you provide; pmt includes neither. |

## Docs

[SPEC.md](SPEC.md) covers the full manifest format, each harness's adapter, naming, pruning and the
checks.

## Development

`cargo test` runs the end-to-end tests in `tests/flow.rs`. They write to a temporary directory, never
to your real configuration.

## License

[MIT](LICENSE)
