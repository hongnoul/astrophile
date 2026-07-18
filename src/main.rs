mod audit;
mod fix;
mod geo;
mod repo;
mod snapshot;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

/// astrophile: growth toolkit for open-source repos.
///
/// Audits a repo's discovery surfaces (README, topics, packaging, AI/GEO
/// artifacts), generates the missing pieces, and tracks star growth over time.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Path to the repo to operate on (defaults to cwd)
    #[arg(global = true, long, short, default_value = ".")]
    path: PathBuf,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Score the repo's discovery surfaces and list gaps
    Audit {
        /// Emit machine-readable JSON
        #[arg(long)]
        json: bool,
    },
    /// Generate missing growth artifacts (llms.txt, examples, packaging, post drafts)
    Fix {
        /// Write artifacts into the repo. Without this, writes drafts to .astrophile/drafts/
        #[arg(long)]
        apply: bool,
    },
    /// Record a timestamped snapshot of stars/forks/traffic to .astrophile/snapshots.jsonl
    Snapshot,
    /// Check whether discovery prompts surface this repo (search engines, optional LLM CLI)
    Geo {
        /// Pipe each prompt through this command (reads prompt on stdin, e.g. an LLM CLI)
        #[arg(long)]
        llm: Option<String>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let repo = repo::Repo::discover(&cli.path)?;
    match cli.command {
        Command::Audit { json } => audit::run(&repo, json),
        Command::Fix { apply } => fix::run(&repo, apply),
        Command::Snapshot => snapshot::run(&repo),
        Command::Geo { llm } => geo::run(&repo, llm.as_deref()),
    }
}
