//! Planning what should be on disk, and build, check and list over that plan.

use crate::claude::{self, Adapter, Claude, Output};
use crate::codex::{self, Codex};
use crate::manifest::{Kind, Manifest, HARNESSES};
use crate::opencode::{KILO, OPENCODE};
use crate::pi::{self, Pi};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// One harness's root and the files pmt wants under it.
pub struct Target {
    pub harness: &'static str,
    pub out: PathBuf,
    /// Every file to write, the routing rules file included.
    pub files: Vec<Output>,
}

pub struct Plan {
    /// Claude first, then the others; only targets that have a root.
    pub targets: Vec<Target>,
    pub routing: Option<String>,
    pub unused: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn plan(dir: &Path, out_override: Option<&Path>) -> Result<Plan, String> {
    let manifest_path = dir.join("manifest.toml");
    let text = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let manifest = Manifest::parse(&text)?;
    // `--out DIR` is the Claude root; any other target goes to `DIR/<harness>`. A non-Claude
    // target still has to be declared in the manifest.
    let root = |harness: &str| -> Option<PathBuf> {
        let declared = manifest.targets.get(harness);
        match out_override {
            Some(p) if harness == claude::HARNESS => Some(p.to_path_buf()),
            Some(p) => declared.map(|_| p.join(harness)),
            None => declared.map(|d| expand_home(d)),
        }
    };

    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    // Prompts: bare markdown, the file stem is the id.
    let mut prompts = BTreeMap::new();
    let prompts_dir = dir.join("prompts");
    let listing =
        fs::read_dir(&prompts_dir).map_err(|e| format!("{}: {e}", prompts_dir.display()))?;
    for item in listing.flatten() {
        let path = item.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let id = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let body = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if body.starts_with("---") {
            errors.push(format!(
                "prompts/{id}.md starts with `---`: prompts carry no frontmatter"
            ));
        }
        prompts.insert(id, body);
    }

    let mut files: Vec<Output> = Vec::new();
    let mut used = BTreeSet::new();
    for entry in &manifest.entries {
        let Some(body) = prompts.get(&entry.prompt) else {
            errors.push(format!("[{}]: no prompts/{}.md", entry.id, entry.prompt));
            continue;
        };
        used.insert(entry.prompt.clone());
        let mut names = Vec::new();
        for variant in &entry.variants {
            let name = variant.output_name(&entry.prompt);
            if !valid_name(&name) {
                errors.push(format!(
                    "[{}]: `{name}` is not usable as a file name",
                    entry.id
                ));
                continue;
            }
            let adapter: &dyn Adapter = match variant.harness.as_str() {
                pi::HARNESS => &Pi,
                codex::HARNESS => &Codex,
                h if h == OPENCODE.harness => &OPENCODE,
                h if h == KILO.harness => &KILO,
                _ => &Claude,
            };
            if root(&variant.harness).is_none() {
                errors.push(match out_override {
                    None => format!(
                        "[{}] {name}: no [targets.{h}] out, and no --out given",
                        entry.id,
                        h = variant.harness
                    ),
                    Some(_) => format!(
                        "[{}] {name}: harness `{h}` has no [targets.{h}] in manifest.toml",
                        entry.id,
                        h = variant.harness
                    ),
                });
                continue;
            }
            warnings.extend(adapter.lint(entry, variant));
            match adapter.render(entry, variant, body) {
                Ok(outputs) => files.extend(outputs),
                Err(e) => errors.push(e),
            }
            names.push(name);
        }
        check_routing_fields(entry, &names, &mut errors);
    }

    let mut seen = BTreeMap::new();
    for file in &files {
        if let Some(first) = seen.insert(file.name.clone(), file.prompt.clone()) {
            errors.push(format!(
                "two variants resolve to the name `{}` (prompts {first} and {})",
                file.name, file.prompt
            ));
        }
    }

    let routing = claude::routing(&manifest.entries);
    if let Some(text) = &routing {
        files.push(Output {
            rel: PathBuf::from(claude::ROUTING_PATH),
            content: text.clone(),
            name: "pmt-routing".into(),
            prompt: "-".into(),
            model: None,
            effort: None,
            kind: Kind::Agent,
            harness: claude::HARNESS,
            listing_chars: text.chars().count(),
        });
    }

    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }

    let mut targets: Vec<Target> = Vec::new();
    for harness in HARNESSES {
        let Some(out) = root(harness) else { continue };
        // Each target prunes what it did not plan, so two in one place would undo each other.
        if let Some(other) = targets.iter().find(|t| t.out == out) {
            return Err(format!(
                "[targets.{}] and [targets.{harness}] have the same out, {}",
                other.harness,
                out.display()
            ));
        }
        let (mine, rest) = files.into_iter().partition(|f| f.harness == harness);
        files = rest;
        targets.push(Target {
            harness,
            out,
            files: mine,
        });
    }
    if let Some(target) = targets.iter().find(|t| t.harness == claude::HARNESS) {
        let generated: BTreeSet<&str> = target
            .files
            .iter()
            .filter(|f| f.kind == Kind::Agent)
            .map(|f| f.name.as_str())
            .collect();
        warnings.extend(dangling_agent_refs(&target.out, &generated));
    }

    let unused = prompts
        .keys()
        .filter(|id| !used.contains(*id))
        .cloned()
        .collect();
    Ok(Plan {
        targets,
        routing,
        unused,
        warnings,
    })
}

fn check_routing_fields(
    entry: &crate::manifest::Entry,
    names: &[String],
    errors: &mut Vec<String>,
) {
    let at = format!("[{}]", entry.id);
    if entry.kind == Kind::Skill && (entry.default.is_some() || entry.replaces.is_some()) {
        errors.push(format!(
            "{at}: default and replaces apply to agents, not skills"
        ));
        return;
    }
    if let Some(default) = &entry.default {
        if let Some(v) = entry
            .variants
            .iter()
            .find(|v| &v.output_name(&entry.prompt) == default && v.harness != claude::HARNESS)
        {
            errors.push(format!(
                "{at}: default `{default}` is a {} variant; the default must be a Claude agent",
                v.harness
            ));
        }
        if !names.contains(default) {
            errors.push(format!(
                "{at}: default `{default}` is not one of its outputs ({})",
                names.join(", ")
            ));
        }
    }
    if let Some(replaces) = &entry.replaces {
        if entry.default.is_none() {
            errors.push(format!("{at}: replaces needs default"));
        }
        if !claude::BUILTIN_AGENTS.contains(&replaces.as_str()) {
            errors.push(format!(
                "{at}: replaces `{replaces}` is not a built-in agent ({})",
                claude::BUILTIN_AGENTS.join(", ")
            ));
        }
    }
}

/// Skills that name a subagent which is neither generated, built in, nor on disk.
fn dangling_agent_refs(out: &Path, generated: &BTreeSet<&str>) -> Vec<String> {
    let mut on_disk = BTreeSet::new();
    if let Ok(listing) = fs::read_dir(out.join("agents")) {
        for item in listing.flatten() {
            if let Some(stem) = item.path().file_stem() {
                on_disk.insert(stem.to_string_lossy().to_string());
            }
        }
    }
    let mut skills = Vec::new();
    collect_skill_files(&out.join("skills"), 0, &mut skills);
    let mut warnings = Vec::new();
    for path in skills {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for part in text.split("subagent_type=\"").skip(1) {
            let Some(name) = part.split('"').next() else {
                continue;
            };
            // A plugin's agent is `plugin:name`; those are not ours to judge.
            if name.is_empty() || name.contains(':') {
                continue;
            }
            if generated.contains(name)
                || on_disk.contains(name)
                || claude::BUILTIN_AGENTS.contains(&name)
            {
                continue;
            }
            warnings.push(format!(
                "{}: subagent_type=\"{name}\" names no known agent",
                path.display()
            ));
        }
    }
    warnings.sort();
    warnings.dedup();
    warnings
}

fn collect_skill_files(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if depth > 4 {
        return;
    }
    let Ok(listing) = fs::read_dir(dir) else {
        return;
    };
    for item in listing.flatten() {
        let path = item.path();
        if path.is_dir() {
            collect_skill_files(&path, depth + 1, found);
        } else if path.file_name().and_then(|n| n.to_str()) == Some("SKILL.md") {
            found.push(path);
        }
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
}

fn expand_home(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match (text.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ if text == "~" => std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or(path.to_path_buf()),
        _ => path.to_path_buf(),
    }
}

/// Whether a file on disk carries pmt's marker: on the first line of a TOML file or the routing
/// file, or opening the frontmatter.
fn is_generated(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    if path.extension().is_some_and(|e| e == "toml") {
        return text.starts_with(claude::FILE_MARKER);
    }
    text.starts_with(claude::ROUTING_MARKER)
        || text
            .strip_prefix("---\n")
            .is_some_and(|rest| rest.starts_with(claude::FILE_MARKER))
}

/// Marked files under the target root, relative to it.
fn generated_on_disk(out: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Ok(listing) = fs::read_dir(out.join("agents")) {
        for item in listing.flatten() {
            let path = item.path();
            let ext = path.extension().and_then(|e| e.to_str());
            if matches!(ext, Some("md" | "toml")) && is_generated(&path) {
                found.push(PathBuf::from("agents").join(item.file_name()));
            }
        }
    }
    if let Ok(listing) = fs::read_dir(out.join("skills")) {
        for item in listing.flatten() {
            if is_generated(&item.path().join("SKILL.md")) {
                found.push(
                    PathBuf::from("skills")
                        .join(item.file_name())
                        .join("SKILL.md"),
                );
            }
        }
    }
    if is_generated(&out.join(claude::ROUTING_PATH)) {
        found.push(PathBuf::from(claude::ROUTING_PATH));
    }
    found.sort();
    found
}

/// What differs between the plan and the disk.
struct Diff {
    blocked: Vec<PathBuf>,
    missing: Vec<PathBuf>,
    changed: Vec<PathBuf>,
    stale: Vec<PathBuf>,
}

fn diff(target: &Target) -> Diff {
    let mut d = Diff {
        blocked: vec![],
        missing: vec![],
        changed: vec![],
        stale: vec![],
    };
    let wanted: BTreeSet<&Path> = target.files.iter().map(|f| f.rel.as_path()).collect();
    for file in &target.files {
        let path = target.out.join(&file.rel);
        if !path.exists() {
            d.missing.push(file.rel.clone());
        } else if !is_generated(&path) {
            d.blocked.push(file.rel.clone());
        } else if fs::read_to_string(&path).ok().as_deref() != Some(file.content.as_str()) {
            d.changed.push(file.rel.clone());
        }
    }
    for rel in generated_on_disk(&target.out) {
        if !wanted.contains(rel.as_path()) {
            d.stale.push(rel);
        }
    }
    d
}

pub fn build(plan: &Plan) -> Result<(), String> {
    let diffs: Vec<(&Target, Diff)> = plan.targets.iter().map(|t| (t, diff(t))).collect();
    // Nothing is written anywhere while any target has an unmarked file in the way.
    let blocked: Vec<String> = diffs
        .iter()
        .flat_map(|(t, d)| {
            d.blocked.iter().map(|rel| {
                format!(
                    "{} exists and was not generated by pmt; move or remove it, or rename the variant",
                    t.out.join(rel).display()
                )
            })
        })
        .collect();
    if !blocked.is_empty() {
        return Err(blocked.join("\n"));
    }
    for (target, d) in &diffs {
        let mut written = 0;
        for file in &target.files {
            if !d.missing.contains(&file.rel) && !d.changed.contains(&file.rel) {
                continue;
            }
            let path = target.out.join(&file.rel);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            fs::write(&path, &file.content).map_err(|e| format!("{}: {e}", path.display()))?;
            written += 1;
        }
        for rel in &d.stale {
            let path = target.out.join(rel);
            fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if rel.starts_with("skills") {
                // Only goes if SKILL.md was all it held.
                let _ = fs::remove_dir(path.parent().unwrap_or(&path));
            }
        }
        println!(
            "{}: wrote {written}, unchanged {}, pruned {}",
            target.out.display(),
            target.files.len() - written,
            d.stale.len()
        );
        for rel in &d.stale {
            println!("  pruned {}", rel.display());
        }
    }
    Ok(())
}

/// True when the disk matches the plan.
pub fn check(plan: &Plan) -> bool {
    let mut all_clean = true;
    for target in &plan.targets {
        let d = diff(target);
        for (label, list) in [
            ("not generated by pmt, in the way", &d.blocked),
            ("missing", &d.missing),
            ("differs", &d.changed),
            ("stale", &d.stale),
        ] {
            for rel in list {
                println!("{label}: {}", target.out.join(rel).display());
            }
        }
        let clean = d.blocked.is_empty()
            && d.missing.is_empty()
            && d.changed.is_empty()
            && d.stale.is_empty();
        if clean {
            println!(
                "{}: up to date ({} files)",
                target.out.display(),
                target.files.len()
            );
        }
        all_clean &= clean;
    }
    all_clean
}

pub fn list(plan: &Plan) {
    let files: Vec<&Output> = plan.targets.iter().flat_map(|t| &t.files).collect();
    let rows: Vec<[String; 7]> = files
        .iter()
        .filter(|f| !(f.harness == claude::HARNESS && f.rel == Path::new(claude::ROUTING_PATH)))
        .map(|f| {
            [
                f.name.clone(),
                f.prompt.clone(),
                f.model.clone().unwrap_or_else(|| "inherit".into()),
                f.effort.clone().unwrap_or_else(|| "inherit".into()),
                f.kind.as_str().to_string(),
                f.harness.to_string(),
                format!("~{}", f.listing_chars / 4),
            ]
        })
        .collect();
    let header = [
        "name", "prompt", "model", "effort", "kind", "target", "tokens",
    ]
    .map(String::from);
    let mut widths = header.clone().map(|h| h.len());
    for row in &rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            *w = (*w).max(cell.len());
        }
    }
    let print = |row: &[String; 7]| {
        let line: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(c, w)| format!("{c:<w$}"))
            .collect();
        println!("{}", line.join("  ").trim_end());
    };
    print(&header);
    for row in &rows {
        print(row);
    }
    // Only Claude's listing and routing file load into every Claude Code session.
    let total: usize = files
        .iter()
        .filter(|f| f.harness == claude::HARNESS)
        .map(|f| f.listing_chars / 4)
        .sum();
    println!(
        "\n{} outputs, ~{total} tokens loaded per Claude Code session (descriptions and routing)",
        rows.len()
    );
    if !plan.unused.is_empty() {
        println!("\nunused prompts: {}", plan.unused.join(", "));
    }
    if let Some(routing) = &plan.routing {
        println!("\n{}:\n{}", claude::ROUTING_PATH, routing.trim_end());
    }
}
