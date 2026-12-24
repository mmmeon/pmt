# pmt

Generates agent and skill files for agent harnesses from bare markdown prompts and a manifest. One
prompt with several model and effort combinations becomes one agent file per combination, and a
routing rules file says which variant to use by default. Prompts stay plain markdown with nothing
harness-specific in them; everything else lives in `manifest.toml`. Claude Code is the main
target: pmt writes `agents/`, `skills/` and `rules/` under the target root that the manifest
names (`[targets.claude] out`, e.g. `~/.claude`). A variant with `harness = "pi"` becomes an agent
file for the pi coding agent instead (`[targets.pi] out`, written to `<out>/agents/`), launched
by `pi-run <name> "<task>"`; the Claude routing file lists such variants so Claude Code knows to
use them. `harness = "codex"`, `"opencode"` or `"kilo"` writes a subagent for use inside that
harness, also to `<out>/agents/`. Every file pmt writes carries a marker, so it prunes its own
stale outputs and never touches hand-written files.

## Layout

- `src/main.rs`: the CLI (`build`, `check`, `list`).
- `src/manifest.rs`: `manifest.toml` parsing: what to build from which prompt, and how.
- `src/claude.rs`: the Claude Code adapter (paths, frontmatter, routing file).
- `src/pi.rs`: the pi adapter (agent files for pi's subagent extension).
- `src/codex.rs`: the Codex adapter (TOML subagent roles).
- `src/opencode.rs`: the opencode adapter, which also serves Kilo.
- `src/output.rs`: the plan of what should be on disk, and `build`, `check` and `list` over it.
- `tests/flow.rs`: end-to-end tests.

The inputs are kept outside this repository, in one directory with `prompts/` and
`manifest.toml`. pmt finds it from `-C DIR`, else the current directory if it has a
`manifest.toml`, else `$XDG_CONFIG_HOME/pmt`.

## Building and running

```
cargo install --path .
cargo test

pmt build     # write all outputs and prune stale ones
pmt check     # exit non-zero if outputs are out of date; writes nothing
pmt list      # outputs, their sizes in tokens, unused prompts and the routing text
```

Every command takes `-C DIR` for the inputs directory and `--out DIR` to override the target
roots (Claude at `DIR`, every other target at `DIR/<harness>`).

## Docs

[SPEC.md](SPEC.md): the manifest format, naming, the adapter for each harness, mounting the outputs
into a jail, the routing rules file, ownership and pruning, checks, and how the tool, inputs and
outputs reach other machines.
