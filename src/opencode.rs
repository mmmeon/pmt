//! The opencode adapter, which also serves Kilo, an opencode fork. Both read
//! `agents/<name>.md` under their config folder. They differ in how frontmatter names a
//! reasoning variant and permissions: Kilo still reads opencode's version 1 fields.

use crate::claude::{describe, markdown, model_sentence, passthrough, Adapter, Output};
use crate::manifest::{yaml_str, Entry, Kind, Variant};
use std::path::PathBuf;

pub const OPENCODE: OpenCode = OpenCode {
    harness: "opencode",
    // Names from version 1, or from other tools, that no longer match anything.
    renamed: &[
        ("bash", "shell"),
        ("task", "subagent"),
        ("write", "edit"),
        ("patch", "edit"),
    ],
};
pub const KILO: OpenCode = OpenCode {
    harness: "kilo",
    renamed: &[
        ("shell", "bash"),
        ("subagent", "task"),
        ("write", "edit"),
        ("patch", "edit"),
    ],
};

const KEYS: [&str; 3] = ["model", "mode", "tools"];
const MODES: [&str; 3] = ["subagent", "primary", "all"];

pub struct OpenCode {
    pub harness: &'static str,
    /// Tool names that match no permission here, and the name that does.
    renamed: &'static [(&'static str, &'static str)],
}

/// One permission: the action, then `(resource pattern, effect)` rules. The last match wins.
type Permission = (String, Vec<(&'static str, &'static str)>);

impl Adapter for OpenCode {
    fn render(&self, entry: &Entry, variant: &Variant, body: &str) -> Result<Vec<Output>, String> {
        let h = self.harness;
        let name = variant.output_name(&entry.prompt);
        let at = format!("[{}] {name}", entry.id);
        if entry.kind == Kind::Skill {
            return Err(format!("{at}: skills are not supported by the {h} target"));
        }
        let pass = passthrough(entry, variant, h, &KEYS, &at)?;
        let model = pass.get("model").cloned();
        if let Some(model) = &model {
            // `#` would name a variant, which is what `effort` is for.
            if !model.contains('/') || model.contains('#') {
                return Err(format!(
                    "{at}: {h}.model `{model}` must be provider/model-id, with no #variant"
                ));
            }
        } else if variant.effort.is_some() {
            return Err(format!(
                "{at}: effort needs {h}.model, since a reasoning variant belongs to a model"
            ));
        }
        let mode = pass.get("mode").map_or("subagent", String::as_str);
        if !MODES.contains(&mode) {
            return Err(format!(
                "{at}: {h}.mode `{mode}` is not supported (known: {})",
                MODES.join(", ")
            ));
        }

        let description = describe(
            entry,
            variant,
            &model_sentence(model.as_deref(), variant.effort.as_deref()),
        );
        let mut front = format!(
            "name: {name}\ndescription: {}\nmode: {mode}\n",
            yaml_str(&description)
        );
        match (&model, &variant.effort) {
            (Some(m), Some(e)) if h == OPENCODE.harness => {
                front.push_str(&format!("model: {}\n", yaml_str(&format!("{m}#{e}"))));
            }
            (Some(m), effort) => {
                front.push_str(&format!("model: {}\n", yaml_str(m)));
                if let Some(e) = effort {
                    front.push_str(&format!("variant: {e}\n"));
                }
            }
            _ => {}
        }
        if let Some(tools) = pass.get("tools") {
            let permissions = self.permissions(tools).map_err(|e| format!("{at}: {e}"))?;
            front.push_str(&self.render_permissions(&permissions));
        }

        Ok(vec![Output {
            rel: PathBuf::from(format!("agents/{name}.md")),
            content: markdown(&entry.prompt, &front, body),
            name,
            prompt: entry.prompt.clone(),
            model,
            effort: variant.effort.clone(),
            kind: entry.kind,
            harness: h,
            listing_chars: description.chars().count(),
        }])
    }

    /// Unknown keys are refused in `render`.
    fn lint(&self, _entry: &Entry, _variant: &Variant) -> Vec<String> {
        Vec::new()
    }
}

impl OpenCode {
    /// `tools` as an allowlist: everything denied, then each named tool allowed.
    fn permissions(&self, tools: &str) -> Result<Vec<Permission>, String> {
        let h = self.harness;
        let mut names: Vec<&str> = Vec::new();
        for tool in tools.split(',').map(str::trim) {
            let valid = |c: char| c.is_ascii_alphanumeric() || "_-*".contains(c);
            if tool.is_empty() || !tool.chars().all(valid) {
                return Err(format!(
                    "{h}.tools `{tools}` is not a comma-separated list of tool names"
                ));
            }
            if let Some((_, right)) = self.renamed.iter().find(|(wrong, _)| *wrong == tool) {
                return Err(format!("{h}.tools: `{tool}` is called `{right}` in {h}"));
            }
            if !names.contains(&tool) {
                names.push(tool);
            }
        }
        let mut out: Vec<Permission> = vec![("*".into(), vec![("*", "deny")])];
        // Both ask before touching anything outside the project; the denial above would
        // otherwise replace that.
        if !names.contains(&"external_directory") {
            out.push(("external_directory".into(), vec![("*", "ask")]));
        }
        for tool in names {
            let mut rules = vec![("*", "allow")];
            if tool == "read" {
                // Their default for .env files, which a plain allow would override.
                rules.extend([
                    ("*.env", "ask"),
                    ("*.env.*", "ask"),
                    ("*.env.example", "allow"),
                ]);
            }
            out.push((tool.to_string(), rules));
        }
        Ok(out)
    }

    fn render_permissions(&self, permissions: &[Permission]) -> String {
        let mut out = String::new();
        if self.harness == OPENCODE.harness {
            out.push_str("permissions:\n");
            for (action, rules) in permissions {
                for (resource, effect) in rules {
                    out.push_str(&format!(
                        "  - {{ action: \"{action}\", resource: \"{resource}\", effect: {effect} }}\n"
                    ));
                }
            }
        } else {
            out.push_str("permission:\n");
            for (action, rules) in permissions {
                if let [(_, effect)] = rules.as_slice() {
                    out.push_str(&format!("  \"{action}\": {effect}\n"));
                    continue;
                }
                out.push_str(&format!("  \"{action}\":\n"));
                for (resource, effect) in rules {
                    out.push_str(&format!("    \"{resource}\": {effect}\n"));
                }
            }
        }
        out
    }
}
