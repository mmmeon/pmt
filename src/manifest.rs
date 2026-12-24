//! manifest.toml: what to build from which prompt, and how.

use std::collections::BTreeMap;
use std::path::PathBuf;
use toml::{Table, Value};

/// Cheapest first; the routing file orders variants by this.
pub const MODELS: [&str; 4] = ["haiku", "sonnet", "opus", "fable"];
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
pub const HARNESSES: [&str; 5] = ["claude", "pi", "codex", "opencode", "kilo"];
/// The harness a variant renders for when it names none.
pub const DEFAULT_HARNESS: &str = "claude";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Agent,
    Skill,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Agent => "agent",
            Kind::Skill => "skill",
        }
    }
}

/// Passthrough frontmatter for one harness: key to a string, boolean or integer.
pub type Pass = BTreeMap<String, Value>;

/// A passthrough scalar as a flat YAML value.
pub fn render(value: &Value) -> String {
    match value {
        Value::String(s) => yaml_str(s),
        other => other.to_string(),
    }
}

#[derive(Debug)]
pub struct Variant {
    /// Which harness this variant renders for (one of `HARNESSES`).
    pub harness: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub name: Option<String>,
    pub when: Option<String>,
    pub pass: BTreeMap<String, Pass>,
}

impl Default for Variant {
    fn default() -> Variant {
        Variant {
            harness: DEFAULT_HARNESS.to_string(),
            model: None,
            effort: None,
            name: None,
            when: None,
            pass: BTreeMap::new(),
        }
    }
}

impl Variant {
    /// `<prompt>-<model>-<effort>`, leaving out inherited parts, unless named.
    pub fn output_name(&self, prompt: &str) -> String {
        if let Some(n) = &self.name {
            return n.clone();
        }
        let mut parts = vec![prompt.to_string()];
        parts.extend(self.model.clone());
        parts.extend(self.effort.clone());
        parts.join("-")
    }

    /// Position on the cost scale: model first, then effort. Inherited sorts last.
    pub fn cost(&self) -> (usize, usize) {
        let rank = |v: &Option<String>, scale: &[&str]| {
            v.as_deref()
                .and_then(|m| scale.iter().position(|s| *s == m))
                .unwrap_or(scale.len())
        };
        (rank(&self.model, &MODELS), rank(&self.effort, &EFFORTS))
    }
}

#[derive(Debug)]
pub struct Entry {
    pub id: String,
    pub kind: Kind,
    pub description: String,
    pub prompt: String,
    pub variants: Vec<Variant>,
    pub default: Option<String>,
    pub replaces: Option<String>,
    pub pass: BTreeMap<String, Pass>,
}

#[derive(Debug)]
pub struct Manifest {
    pub targets: BTreeMap<String, PathBuf>,
    pub entries: Vec<Entry>,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let table: Table = text.parse().map_err(|e| format!("manifest.toml: {e}"))?;
        let mut targets = BTreeMap::new();
        let mut entries = Vec::new();
        let mut errors = Vec::new();
        for (key, value) in &table {
            if key == "targets" {
                match parse_targets(value) {
                    Ok(t) => targets = t,
                    Err(e) => errors.push(e),
                }
                continue;
            }
            match parse_entry(key, value) {
                Ok(e) => entries.push(e),
                Err(e) => errors.push(e),
            }
        }
        if errors.is_empty() {
            Ok(Manifest { targets, entries })
        } else {
            Err(errors.join("\n"))
        }
    }
}

fn parse_targets(value: &Value) -> Result<BTreeMap<String, PathBuf>, String> {
    let table = value.as_table().ok_or("[targets] must be a table")?;
    let mut out = BTreeMap::new();
    for (harness, t) in table {
        if !HARNESSES.contains(&harness.as_str()) {
            return Err(format!(
                "[targets.{harness}]: unknown harness (known: {})",
                HARNESSES.join(", ")
            ));
        }
        let t = t
            .as_table()
            .ok_or(format!("[targets.{harness}] must be a table"))?;
        for (k, v) in t {
            match k.as_str() {
                "out" => {
                    let s = v
                        .as_str()
                        .ok_or(format!("[targets.{harness}] out must be a string"))?;
                    out.insert(harness.clone(), PathBuf::from(s));
                }
                _ => return Err(format!("[targets.{harness}]: unknown key `{k}`")),
            }
        }
    }
    Ok(out)
}

fn parse_entry(id: &str, value: &Value) -> Result<Entry, String> {
    let at = format!("[{id}]");
    let table = value.as_table().ok_or(format!("{at} must be a table"))?;
    let mut kind = None;
    let mut description = None;
    let mut prompt = None;
    let mut variants = Vec::new();
    let mut default = None;
    let mut replaces = None;
    let mut pass = BTreeMap::new();
    for (k, v) in table {
        match k.as_str() {
            "kind" => {
                kind = Some(match string(&at, k, v)?.as_str() {
                    "agent" => Kind::Agent,
                    "skill" => Kind::Skill,
                    other => return Err(format!("{at} kind `{other}`: expected agent or skill")),
                })
            }
            "description" => description = Some(string(&at, k, v)?),
            "prompt" => prompt = Some(string(&at, k, v)?),
            "default" => default = Some(string(&at, k, v)?),
            "replaces" => replaces = Some(string(&at, k, v)?),
            "variants" => {
                let list = v
                    .as_array()
                    .ok_or(format!("{at} variants must be a list"))?;
                for (i, item) in list.iter().enumerate() {
                    variants.push(parse_variant(&format!("{at} variants[{i}]"), item)?);
                }
            }
            h if HARNESSES.contains(&h) => {
                pass.insert(h.to_string(), parse_pass(&format!("[{id}.{h}]"), v)?);
            }
            _ => return Err(format!("{at}: unknown key `{k}`")),
        }
    }
    if variants.is_empty() {
        variants.push(Variant::default());
    }
    Ok(Entry {
        id: id.to_string(),
        kind: kind.ok_or(format!("{at}: kind is required (agent or skill)"))?,
        description: description.ok_or(format!("{at}: description is required"))?,
        prompt: prompt.unwrap_or_else(|| id.to_string()),
        variants,
        default,
        replaces,
        pass,
    })
}

fn parse_variant(at: &str, value: &Value) -> Result<Variant, String> {
    if let Some(s) = value.as_str() {
        let (model, effort) = s
            .split_once(':')
            .ok_or(format!("{at} `{s}`: expected \"model:effort\""))?;
        return Ok(Variant {
            model: choice(at, "model", model, &MODELS)?,
            effort: choice(at, "effort", effort, &EFFORTS)?,
            ..Variant::default()
        });
    }
    let table = value
        .as_table()
        .ok_or(format!("{at}: expected \"model:effort\" or a table"))?;
    let mut variant = Variant::default();
    for (k, v) in table {
        match k.as_str() {
            "model" => variant.model = choice(at, k, &string(at, k, v)?, &MODELS)?,
            "effort" => variant.effort = choice(at, k, &string(at, k, v)?, &EFFORTS)?,
            "name" => variant.name = Some(string(at, k, v)?),
            "when" => variant.when = Some(string(at, k, v)?),
            "harness" => {
                let h = string(at, k, v)?;
                if !HARNESSES.contains(&h.as_str()) {
                    return Err(format!(
                        "{at}: unknown harness `{h}` (known: {})",
                        HARNESSES.join(", ")
                    ));
                }
                variant.harness = h;
            }
            h if HARNESSES.contains(&h) => {
                variant
                    .pass
                    .insert(h.to_string(), parse_pass(&format!("{at}.{h}"), v)?);
            }
            _ => return Err(format!("{at}: unknown key `{k}`")),
        }
    }
    if variant.harness != DEFAULT_HARNESS {
        let h = &variant.harness;
        if let Some(model) = &variant.model {
            return Err(format!(
                "{at}: model `{model}` is a Claude family name; a {h} variant takes its model from {h}.model"
            ));
        }
        if variant.name.is_none() {
            return Err(format!("{at}: a {h} variant needs a name"));
        }
    }
    if let Some(other) = variant.pass.keys().find(|k| **k != variant.harness) {
        return Err(format!(
            "{at}: a {other} table on a {} variant would never be used",
            variant.harness
        ));
    }
    Ok(variant)
}

fn parse_pass(at: &str, value: &Value) -> Result<Pass, String> {
    let table = value.as_table().ok_or(format!("{at} must be a table"))?;
    let mut pass = Pass::new();
    for (k, v) in table {
        if !matches!(v, Value::String(_) | Value::Boolean(_) | Value::Integer(_)) {
            return Err(format!(
                "{at} {k}: only strings, booleans and integers pass through"
            ));
        }
        pass.insert(k.clone(), v.clone());
    }
    Ok(pass)
}

fn string(at: &str, key: &str, value: &Value) -> Result<String, String> {
    value
        .as_str()
        .map(str::to_string)
        .ok_or(format!("{at} {key} must be a string"))
}

/// A model or effort value: one of `allowed`, or `inherit` (which is `None`).
fn choice(at: &str, key: &str, value: &str, allowed: &[&str]) -> Result<Option<String>, String> {
    if value == "inherit" {
        Ok(None)
    } else if allowed.contains(&value) {
        Ok(Some(value.to_string()))
    } else {
        Err(format!(
            "{at}: unknown {key} `{value}` (known: {}, inherit)",
            allowed.join(", ")
        ))
    }
}

/// A flat YAML scalar: plain where that is unambiguous, double-quoted otherwise.
pub fn yaml_str(s: &str) -> String {
    let reserved = matches!(
        s.to_ascii_lowercase().as_str(),
        "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "~"
    );
    let plain = !s.is_empty()
        && s == s.trim()
        && !s.contains(": ")
        && !s.contains(" #")
        && !s.contains('\n')
        && !s.ends_with(':')
        && !s.starts_with(|c: char| "\"'[]{}&*!|>%@`#-?,".contains(c))
        && !reserved
        && s.parse::<f64>().is_err();
    if plain {
        s.to_string()
    } else {
        format!(
            "\"{}\"",
            s.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\n', "\\n")
        )
    }
}
