//! The Codex adapter: custom agent (subagent role) files, one TOML file each.

use crate::claude::{describe, model_sentence, passthrough, Adapter, Output, FILE_MARKER};
use crate::manifest::{Entry, Kind, Variant};
use std::path::PathBuf;
use toml::Value;

pub const HARNESS: &str = "codex";

/// Passthrough keys. A role file is read as a whole Codex config, but Codex applies only its
/// model settings and what it switches off; `sandbox_mode` and the like are dropped silently.
const KEYS: [&str; 3] = ["model", "model_reasoning_summary", "model_verbosity"];

pub struct Codex;

impl Adapter for Codex {
    fn render(&self, entry: &Entry, variant: &Variant, body: &str) -> Result<Vec<Output>, String> {
        let name = variant.output_name(&entry.prompt);
        let at = format!("[{}] {name}", entry.id);
        if entry.kind == Kind::Skill {
            return Err(format!(
                "{at}: skills are not supported by the codex target"
            ));
        }
        // Codex refuses a role file with blank instructions, and only logs that it did.
        if body.trim().is_empty() {
            return Err(format!("{at}: prompts/{}.md is empty", entry.prompt));
        }
        let pass = passthrough(entry, variant, HARNESS, &KEYS, &at)?;
        let model = pass.get("model").cloned();

        let description = describe(
            entry,
            variant,
            &model_sentence(model.as_deref(), variant.effort.as_deref()),
        );
        let mut keys = vec![("name", name.clone()), ("description", description.clone())];
        keys.extend(model.clone().map(|m| ("model", m)));
        keys.extend(
            variant
                .effort
                .clone()
                .map(|e| ("model_reasoning_effort", e)),
        );
        for key in &KEYS[1..] {
            keys.extend(pass.get(key).cloned().map(|v| (*key, v)));
        }
        keys.push(("developer_instructions", format!("{}\n", body.trim())));

        let mut content = format!("{FILE_MARKER}prompts/{}.md — do not edit\n", entry.prompt);
        for (k, v) in keys {
            content.push_str(&format!("{k} = {}\n", Value::String(v)));
        }

        Ok(vec![Output {
            rel: PathBuf::from(format!("agents/{name}.toml")),
            content,
            name,
            prompt: entry.prompt.clone(),
            model,
            effort: variant.effort.clone(),
            kind: entry.kind,
            harness: HARNESS,
            listing_chars: description.chars().count(),
        }])
    }

    /// Unknown keys are refused in `render`.
    fn lint(&self, _entry: &Entry, _variant: &Variant) -> Vec<String> {
        Vec::new()
    }
}
