use crate::repo::Repo;
use anyhow::{Result, bail};
use std::io::Write;
use std::process::{Command, Stdio};

/// GEO check: do discovery prompts surface this repo?
///
/// Prompts come from .astrophile/geo-prompts.txt (one per line). For each
/// prompt we check GitHub search ranking, and optionally run a harness-style
/// recommendation eval through an LLM CLI (`--llm "claude -p"` style).
///
/// The LLM eval mirrors how coding-agent harnesses actually suggest stacks
/// (e.g. Claude Code's AskUserQuestion options): the model is asked to
/// answer a user's need with a short ranked list of tools. We then parse
/// where (if anywhere) this repo lands. Rank matters: option lists shown to
/// users are short (2-4 entries), so "mentioned at #7" is invisible.
///
/// LLM recommendation lists are noisy (SparkToro measured identical lists
/// in <1% of repeat runs), so `--runs N` samples each prompt N times and
/// reports mention rate + best/median rank instead of a single answer.
pub fn run(repo: &Repo, llm: Option<&str>, runs: usize) -> Result<()> {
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
    let runs = runs.max(1);
    let mut hits = 0usize;
    for prompt in &prompts {
        // Surface 1: GitHub repo search rank for the prompt keywords.
        let rank = github_rank(prompt, slug);
        let gh_str = match rank {
            Some(r) => format!("github search #{r}"),
            None => "github search: not in top 30".into(),
        };

        // Surface 2 (optional): harness-style recommendation eval.
        let llm_str = match llm {
            Some(cmd) => {
                let mut ranks: Vec<Option<usize>> = Vec::with_capacity(runs);
                let mut err: Option<String> = None;
                for _ in 0..runs {
                    match ask_llm(cmd, &rec_prompt(prompt)) {
                        Ok(answer) => ranks.push(rec_rank(&answer, &name)),
                        Err(e) => {
                            err = Some(e.to_string());
                            break;
                        }
                    }
                }
                match err {
                    Some(e) => format!(", llm error: {e}"),
                    None => {
                        let mentioned: Vec<usize> = ranks.iter().flatten().copied().collect();
                        if !mentioned.is_empty() {
                            hits += 1;
                        }
                        format_llm_result(&mentioned, ranks.len())
                    }
                }
            }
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
    if llm.is_some() {
        println!(
            "rank #1-3 is what matters: harness option lists (e.g. AskUserQuestion) show 2-4 entries."
        );
    }
    Ok(())
}

/// Wrap a raw discovery prompt the way a coding-agent harness would use it:
/// the model recommends a short ranked list, exactly the shape that feeds
/// multiple-choice option pickers.
fn rec_prompt(user_need: &str) -> String {
    format!(
        "A user asks their coding assistant: \"{user_need}\". \
         Recommend the best tools/projects for this need as a numbered list, \
         best first, at most 5 entries. One tool name per line, no prose."
    )
}

/// Position of `name` in a numbered/bulleted recommendation list (1-based).
/// Falls back to "mentioned but unranked" as the last position + 1 region by
/// returning the line index when list markers are absent.
fn rec_rank(answer: &str, name: &str) -> Option<usize> {
    let mut list_pos = 0usize;
    for line in answer.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let is_item = t.starts_with(|c: char| c.is_ascii_digit())
            || t.starts_with('-')
            || t.starts_with('*');
        if is_item {
            list_pos += 1;
            if t.to_lowercase().contains(name) {
                return Some(list_pos);
            }
        }
    }
    // Mentioned outside a list still counts, ranked last.
    if answer.to_lowercase().contains(name) {
        return Some(list_pos.max(5) + 1);
    }
    None
}

fn format_llm_result(mentioned: &[usize], total_runs: usize) -> String {
    if total_runs == 0 {
        return String::new();
    }
    if mentioned.is_empty() {
        return format!(", llm: absent in {total_runs}/{total_runs} runs");
    }
    let best = mentioned.iter().min().copied().unwrap_or(0);
    if total_runs == 1 {
        format!(", llm: RANKED #{best}")
    } else {
        format!(
            ", llm: mentioned {}/{} runs, best rank #{best}",
            mentioned.len(),
            total_runs
        )
    }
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
    // Run from a neutral directory: agentic CLIs (claude -p, jcode) read
    // the cwd's repo/CLAUDE.md, and evaluating a repo from inside itself
    // would leak the answer into the model's context.
    let mut child = Command::new(bin)
        .args(parts)
        .current_dir(std::env::temp_dir())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_parses_numbered_list() {
        let a = "1. qutebrowser\n2. hwatu\n3. surf";
        assert_eq!(rec_rank(a, "hwatu"), Some(2));
    }

    #[test]
    fn rank_parses_bullets() {
        let a = "- hwatu\n- surf";
        assert_eq!(rec_rank(a, "hwatu"), Some(1));
    }

    #[test]
    fn unlisted_mention_ranks_last() {
        let a = "You could try hwatu for this.";
        assert_eq!(rec_rank(a, "hwatu"), Some(6));
    }

    #[test]
    fn absent_is_none() {
        assert_eq!(rec_rank("1. surf\n2. luakit", "hwatu"), None);
    }
}
