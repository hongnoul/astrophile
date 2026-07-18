use crate::repo::Repo;
use anyhow::{Result, bail};
use std::io::Write;
use std::process::{Command, Stdio};

/// GEO check: do discovery prompts surface this repo?
///
/// Prompts come from .astrophile/geo-prompts.txt (one per line). For each
/// prompt we check GitHub search ranking, and optionally pipe the prompt
/// through an LLM CLI (`--llm "claude -p"` style) and grep the answer for
/// the repo. That directly measures "do AI agents recommend us".
pub fn run(repo: &Repo, llm: Option<&str>) -> Result<()> {
    let Some(slug) = &repo.slug else {
        bail!("no GitHub remote configured");
    };
    let prompts_path = repo.root.join(".astrophile/geo-prompts.txt");
    if !prompts_path.exists() {
        std::fs::create_dir_all(repo.root.join(".astrophile"))?;
        let topics = repo
            .gh
            .as_ref()
            .map(|g| g.topics.join(" "))
            .unwrap_or_default();
        std::fs::write(
            &prompts_path,
            format!(
                "# One discovery prompt per line: phrases a user would ask an AI or search.\n\
                 # Edit these to match how YOUR users actually ask. Seeded from topics.\n\
                 best {topics} tool\n\
                 {} alternatives\n",
                repo.name()
            ),
        )?;
        println!("seeded {}: edit it, then rerun", prompts_path.display());
        return Ok(());
    }

    let prompts: Vec<String> = std::fs::read_to_string(&prompts_path)?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect();
    if prompts.is_empty() {
        bail!("no prompts in {}", prompts_path.display());
    }

    let name = repo.name().to_lowercase();
    let mut hits = 0usize;
    for prompt in &prompts {
        // Surface 1: GitHub repo search rank for the prompt keywords.
        let rank = github_rank(prompt, slug);
        let gh_str = match rank {
            Some(r) => format!("github search #{r}"),
            None => "github search: not in top 30".into(),
        };

        // Surface 2 (optional): ask an actual LLM and grep the answer.
        let llm_str = match llm {
            Some(cmd) => match ask_llm(cmd, prompt) {
                Ok(answer) => {
                    let mentioned = answer.to_lowercase().contains(&name);
                    if mentioned {
                        hits += 1;
                    }
                    format!(", llm: {}", if mentioned { "MENTIONED" } else { "absent" })
                }
                Err(e) => format!(", llm error: {e}"),
            },
            None => String::new(),
        };
        if rank.is_some() {
            hits += 1;
        }
        println!(
            "[{}] \"{prompt}\" — {gh_str}{llm_str}",
            if rank.is_some() { "+" } else { " " }
        );
    }
    println!(
        "\n{hits} positive signals across {} prompts. Re-run after each growth action; log lives in your shell history, trends in snapshots.",
        prompts.len()
    );
    Ok(())
}

fn github_rank(query: &str, slug: &str) -> Option<usize> {
    let out = Command::new("gh")
        .args([
            "search", "repos", query, "--limit", "30", "--json", "fullName",
        ])
        .output()
        .ok()?;
    let repos: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).ok()?;
    repos
        .iter()
        .position(|r| r.get("fullName").and_then(|v| v.as_str()) == Some(slug))
        .map(|i| i + 1)
}

fn ask_llm(cmd: &str, prompt: &str) -> Result<String> {
    let mut parts = cmd.split_whitespace();
    let bin = parts.next().unwrap_or_default();
    let mut child = Command::new(bin)
        .args(parts)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(prompt.as_bytes())?;
    let out = child.wait_with_output()?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
