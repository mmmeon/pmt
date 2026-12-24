mod claude;
mod codex;
mod manifest;
mod opencode;
mod output;
mod pi;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "pmt",
    version,
    about = "Generate agent and skill files from bare prompts and a manifest"
)]
struct Cli {
    /// Directory holding manifest.toml and prompts/ (default: the current directory if it has
    /// a manifest.toml, else $XDG_CONFIG_HOME/pmt)
    #[arg(short = 'C', long = "dir", global = true)]
    dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write all outputs and prune stale ones
    Build {
        /// Target root, in place of the manifest's
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Exit non-zero if the disk differs from what build would write; writes nothing
    Check {
        /// Target root, in place of the manifest's
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// One row per output, with what each costs in the listing
    List {
        /// Target root, in place of the manifest's
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let out = match &cli.command {
        Command::Build { out } | Command::Check { out } | Command::List { out } => out.clone(),
    };
    let dir = match cli.dir.clone().map(Ok).unwrap_or_else(default_dir) {
        Ok(dir) => dir,
        Err(e) => return fail(&e),
    };
    let plan = match output::plan(&dir, out.as_deref()) {
        Ok(plan) => plan,
        Err(e) => return fail(&e),
    };
    for warning in &plan.warnings {
        eprintln!("warning: {warning}");
    }
    match cli.command {
        Command::Build { .. } => match output::build(&plan) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(&e),
        },
        Command::Check { .. } => {
            if output::check(&plan) {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Command::List { .. } => {
            output::list(&plan);
            ExitCode::SUCCESS
        }
    }
}

/// Where the manifest is when `-C` is not given: here, else the user's config directory.
fn default_dir() -> Result<PathBuf, String> {
    if std::path::Path::new("manifest.toml").exists() {
        return Ok(PathBuf::from("."));
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|base| base.join("pmt"));
    match config {
        Some(dir) if dir.join("manifest.toml").exists() => Ok(dir),
        Some(dir) => Err(format!(
            "no manifest.toml here or in {}; pass -C DIR",
            dir.display()
        )),
        None => Err("no manifest.toml here; pass -C DIR".into()),
    }
}

fn fail(message: &str) -> ExitCode {
    for line in message.lines() {
        eprintln!("pmt: {line}");
    }
    ExitCode::FAILURE
}
