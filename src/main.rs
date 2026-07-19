mod audit;
mod creds;
mod fix;
mod geo;
mod login;
mod post;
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
        /// Sample each prompt N times through the LLM (recommendation lists are noisy)
        #[arg(long, default_value_t = 1)]
        runs: usize,
    },
    /// Connect a service (reddit, hn, aur): guided one-time setup, validated, stored securely
    Login {
        /// Service to connect. Omit to show connection status.
        service: Option<String>,
        /// Show which services are connected
        #[arg(long)]
        status: bool,
        /// Remove stored credentials for the service
        #[arg(long)]
        logout: bool,
    },
    /// Publish a launch post using stored credentials (see `login`)
    Post {
        /// Service: hn or reddit
        service: String,
        #[arg(long)]
        title: String,
        /// Link post target URL
        #[arg(long)]
        url: Option<String>,
        /// Text post body (reddit only)
        #[arg(long)]
        text: Option<String>,
        /// Subreddit name without r/ (reddit only)
        #[arg(long)]
        sub: Option<String>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    // login/post are repo-independent: no git discovery needed.
    match &cli.command {
        Command::Login { service, status, logout } => {
            return login::run(service.as_deref(), *status, *logout);
        }
        Command::Post { service, title, url, text, sub } => {
            return post::run(service, title, url.as_deref(), text.as_deref(), sub.as_deref());
        }
        _ => {}
    }
    let repo = repo::Repo::discover(&cli.path)?;
    match cli.command {
        Command::Audit { json } => audit::run(&repo, json),
        Command::Fix { apply } => fix::run(&repo, apply),
        Command::Snapshot => snapshot::run(&repo),
        Command::Geo { llm, runs } => geo::run(&repo, llm.as_deref(), runs),
        Command::Login { .. } | Command::Post { .. } => unreachable!(),
    }
}
