//! The pi adapter: agent files for pi's subagent extension, run through `pi-run`.

use crate::claude::{describe, Adapter, Output, FILE_MARKER};
use crate::manifest::{yaml_str, Entry, Kind, Variant};
use std::collections::BTreeMap;
use std::path::PathBuf;
use toml::Value;

pub const HARNESS: &str = "pi";
/// The wrapper that launches a pi agent; the routing file tells the orchestrator to use it.
pub const RUNNER: &str = "pi-run";

/// Passthrough keys pi takes. They are written as `model`, `fallback`, `thinking`, `tools`, `scope`.
const KEYS: [&str; 4] = ["model", "fallback", "tools", "scope"];
const SCOPES: [&str; 1] = ["public"];

pub struct Pi;

impl Adapter for Pi {
    fn render(&self, entry: &Entry, variant: &Variant, body: &str) -> Result<Vec<Output>, String> {
        let name = variant.output_name(&entry.prompt);
        let at = format!("[{}] {name}", entry.id);
        if entry.kind == Kind::Skill {
            return Err(format!("{at}: skills are not supported by the pi target"));
        }

        // Entry table first, then the variant's, so the variant wins.
        let mut pass: BTreeMap<&str, String> = BTreeMap::new();
        for table in [entry.pass.get(HARNESS), variant.pass.get(HARNESS)]
            .into_iter()
            .flatten()
        {
            for (k, v) in table {
                if !KEYS.contains(&k.as_str()) {
                    return Err(format!(
                        "{at}: unknown pi key `{k}` (known: {})",
                        KEYS.join(", ")
                    ));
                }
                let Value::String(s) = v else {
                    return Err(format!("{at}: pi.{k} must be a string"));
                };
                pass.insert(k.as_str(), s.trim().to_string());
            }
        }
        let get = |key: &str| pass.get(key).filter(|v| !v.is_empty()).cloned();
        let model = get("model").ok_or(format!(
            "{at}: pi.model is required (a pi provider/model-id, e.g. opencode/big-pickle)"
        ))?;
        let scope = get("scope").unwrap_or_else(|| "public".into());
        if !SCOPES.contains(&scope.as_str()) {
            return Err(format!(
                "{at}: pi.scope `{scope}` is not supported (known: {})",
                SCOPES.join(", ")
            ));
        }

        let sentence = match &variant.effort {
            Some(e) => format!("Model: {model}, thinking: {e}."),
            None => format!("Model: {model}."),
        };
        let description = describe(entry, variant, &sentence);
        let mut keys: Vec<(&str, String)> = vec![
            ("name", name.clone()),
            ("description", yaml_str(&description)),
            ("model", yaml_str(&model)),
        ];
        if let Some(fallback) = get("fallback") {
            keys.push(("fallback", yaml_str(&fallback)));
        }
        if let Some(effort) = &variant.effort {
            keys.push(("thinking", effort.clone()));
        }
        if let Some(tools) = get("tools") {
            keys.push(("tools", yaml_str(&tools)));
        }
        keys.push(("scope", scope));

        let mut content = format!(
            "---\n{FILE_MARKER}prompts/{}.md — do not edit\n",
            entry.prompt
        );
        for (k, v) in &keys {
            content.push_str(&format!("{k}: {v}\n"));
        }
        content.push_str("---\n\n");
        content.push_str(body.trim());
        content.push('\n');

        Ok(vec![Output {
            rel: PathBuf::from(format!("agents/{name}.md")),
            content,
            name,
            prompt: entry.prompt.clone(),
            model: Some(model),
            effort: variant.effort.clone(),
            kind: entry.kind,
            harness: HARNESS,
            listing_chars: description.chars().count(),
        }])
    }

    /// Unknown keys are refused in `render`, since pi has a short, fixed list.
    fn lint(&self, _entry: &Entry, _variant: &Variant) -> Vec<String> {
        Vec::new()
    }
}
