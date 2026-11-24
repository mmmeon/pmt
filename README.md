# pmt

Generates agent and skill files for agent harnesses from bare markdown prompts and a manifest. One
prompt with several model and effort combinations becomes one agent file per combination, and a
routing rules file says which variant to use by default. Prompts stay plain markdown with nothing
harness-specific in them; everything else lives in `manifest.toml`. Claude Code is the only target
so far: pmt writes `agents/`, `skills/` and `rules/` under the target root that the manifest
names (`[targets.claude] out`, e.g. `~/.claude`). Every file it writes carries a marker, so it
prunes its own stale outputs and never touches hand-written files.

## Layout

- `src/main.rs`: the CLI (`build`, `check`, `list`).
- `src/manifest.rs`: `manifest.toml` parsing: what to build from which prompt, and how.
- `src/claude.rs`: the Claude Code adapter (paths, frontmatter, routing file).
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

Every command takes `-C DIR` for the inputs directory and `--out DIR` to override the target root.

## Docs

[SPEC.md](SPEC.md): the manifest format, naming, the Claude adapter, the routing rules file,
ownership and pruning, checks, and how the tool, inputs and outputs reach other machines.
