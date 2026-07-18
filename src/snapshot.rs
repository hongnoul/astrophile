use crate::repo::{Repo, gh_api};
use anyhow::{Result, bail};
use serde_json::json;
use std::fs::OpenOptions;
use std::io::Write;

/// Append a timestamped growth snapshot to .astrophile/snapshots.jsonl.
/// Traffic endpoints (views/clones/referrers) need push access; absent
/// values are recorded as null so trends stay comparable.
pub fn run(repo: &Repo) -> Result<()> {
    let Some(slug) = &repo.slug else {
        bail!("no GitHub remote: snapshot needs a github.com origin");
    };
    let Some(gh) = &repo.gh else {
        bail!("gh metadata unavailable: is `gh` authenticated?");
    };

    let views = gh_api(&format!("repos/{slug}/traffic/views"));
    let clones = gh_api(&format!("repos/{slug}/traffic/clones"));
    let referrers = gh_api(&format!("repos/{slug}/traffic/popular/referrers"));

    let snap = json!({
        "at": chrono::Utc::now().to_rfc3339(),
        "stars": gh.stars,
        "forks": gh.forks,
        "views_14d": views.as_ref().and_then(|v| v.get("count")),
        "uniques_14d": views.as_ref().and_then(|v| v.get("uniques")),
        "clones_14d": clones.as_ref().and_then(|v| v.get("count")),
        "referrers": referrers,
    });

    let dir = repo.root.join(".astrophile");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("snapshots.jsonl");
    let mut f = OpenOptions::new().create(true).append(true).open(&path)?;
    writeln!(f, "{snap}")?;

    // Delta vs previous snapshot for immediate feedback.
    let lines: Vec<String> = std::fs::read_to_string(&path)?
        .lines()
        .map(str::to_string)
        .collect();
    if lines.len() >= 2
        && let Ok(prev) = serde_json::from_str::<serde_json::Value>(&lines[lines.len() - 2])
    {
        let prev_stars = prev.get("stars").and_then(|v| v.as_u64()).unwrap_or(0);
        let delta = gh.stars as i64 - prev_stars as i64;
        println!(
            "snapshot #{}: {} stars ({delta:+} since {})",
            lines.len(),
            gh.stars,
            prev.get("at").and_then(|v| v.as_str()).unwrap_or("?")
        );
        return Ok(());
    }
    println!("snapshot #1: {} stars, {} forks", gh.stars, gh.forks);
    Ok(())
}
