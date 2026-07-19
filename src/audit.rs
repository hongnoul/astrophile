use crate::repo::Repo;
use anyhow::Result;
use serde::Serialize;

#[derive(Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Warn,
    Fail,
}

#[derive(Serialize)]
pub struct Check {
    pub id: &'static str,
    pub surface: &'static str,
    pub status: Status,
    pub detail: String,
    /// What `astrophile fix` or the human should do.
    pub action: String,
    pub weight: u32,
}

fn check(
    id: &'static str,
    surface: &'static str,
    weight: u32,
    ok: bool,
    warn: bool,
    detail: impl Into<String>,
    action: impl Into<String>,
) -> Check {
    let status = if ok {
        Status::Pass
    } else if warn {
        Status::Warn
    } else {
        Status::Fail
    };
    Check {
        id,
        surface,
        status,
        detail: detail.into(),
        action: action.into(),
        weight,
    }
}

pub fn checks(repo: &Repo) -> Vec<Check> {
    let mut out = Vec::new();
    let readme = repo.readme().unwrap_or_default();
    let readme_lc = readme.to_lowercase();
    let files = repo.root_files();
    let has = |n: &str| files.iter().any(|f| f == n);
    let dir = |n: &str| repo.root.join(n).is_dir();

    // --- README conversion surfaces ---
    out.push(check(
        "readme-exists",
        "readme",
        3,
        !readme.is_empty(),
        false,
        if readme.is_empty() {
            "no README found"
        } else {
            "present"
        },
        "write a README: it is the landing page for every discovery channel",
    ));
    // Only actual embeds count: `![...](x.gif)`, <img>, <video>. Plain filename
    // mentions (CLI examples) and badges (shields/badgen/badge.svg) do not.
    let has_media = readme_lc.lines().any(|l| {
        let is_embed = ((l.contains("![") || l.contains("<img"))
            && (l.contains(".gif")
                || l.contains(".webp")
                || l.contains(".mp4")
                || l.contains(".png")
                || l.contains(".svg")))
            || l.contains("<video");
        let is_badge = l.contains("shields.io")
            || l.contains("badgen.net")
            || l.contains("badge.svg")
            || l.contains("/badge/");
        is_embed && !is_badge
    });
    out.push(check(
        "readme-demo-media",
        "readme",
        3,
        has_media,
        false,
        if has_media {
            "README embeds media"
        } else {
            "no screenshot/GIF in README"
        },
        "add a demo GIF/screenshot near the top: visual proof converts visitors to stars",
    ));
    let has_comparison = readme_lc.contains(" vs ")
        || readme_lc.contains("comparison")
        || readme_lc.contains("alternatives");
    out.push(check(
        "readme-comparison",
        "geo",
        2,
        has_comparison,
        false,
        if has_comparison { "comparison content found" } else { "no 'X vs Y' / alternatives section" },
        "add an honest comparison section: AI assistants retrieve comparison phrasing when users ask 'best X for Y'",
    ));
    let has_install = readme_lc.contains("install");
    out.push(check(
        "readme-install",
        "readme",
        2,
        has_install,
        false,
        if has_install {
            "install instructions found"
        } else {
            "no install section"
        },
        "add copy-pasteable install instructions",
    ));

    // --- GitHub metadata surfaces ---
    if let Some(gh) = &repo.gh {
        let n = gh.topics.len();
        out.push(check(
            "gh-topics",
            "github",
            3,
            n >= 6,
            n >= 3,
            format!("{n} topics set"),
            "set 6-12 topics incl. ecosystem terms (e.g. hyprland, sway): topics feed GitHub discovery and AI crawlers",
        ));
        let d = gh.description.as_deref().unwrap_or("");
        out.push(check(
            "gh-description",
            "github",
            2,
            d.len() >= 30,
            !d.is_empty(),
            if d.is_empty() { "empty description".into() } else { format!("{} chars", d.len()) },
            "write a keyword-rich one-liner: it appears in GitHub search, Google, and LLM retrieval",
        ));
        let hp = gh.homepage.as_deref().unwrap_or("");
        out.push(check(
            "gh-homepage",
            "github",
            1,
            !hp.is_empty(),
            false,
            if hp.is_empty() { "homepage URL not set".into() } else { format!("homepage: {hp}") },
            "set the repo homepage URL (gh repo edit --homepage): it renders beside the description on every discovery surface",
        ));
        out.push(check(
            "gh-release",
            "github",
            2,
            gh.latest_release.is_some(),
            false,
            if gh.latest_release.is_some() {
                "has releases"
            } else {
                "no releases"
            },
            "tag releases: release feeds power newsletters, packagers, and 'trending' surfaces",
        ));
        out.push(check(
            "gh-license",
            "github",
            2,
            gh.license.is_some(),
            false,
            if gh.license.is_some() {
                "license detected"
            } else {
                "no license detected"
            },
            "add a LICENSE file: unlicensed repos get excluded from lists and packaging",
        ));
    } else {
        out.push(check(
            "gh-remote",
            "github",
            3,
            false,
            repo.slug.is_some(),
            "GitHub metadata unavailable (no remote or gh failure)",
            "push to GitHub and authenticate `gh` so astrophile can audit metadata",
        ));
    }

    // --- AI / GEO surfaces ---
    out.push(check(
        "geo-llms-txt",
        "geo",
        2,
        has("llms.txt"),
        false,
        if has("llms.txt") {
            "llms.txt present"
        } else {
            "no llms.txt"
        },
        "add llms.txt: a plain-prose summary AI crawlers ingest verbatim",
    ));
    out.push(check(
        "geo-examples",
        "geo",
        2,
        dir("examples"),
        false,
        if dir("examples") {
            "examples/ present"
        } else {
            "no examples/ directory"
        },
        "ship real config examples: GitHub code search results are what coding agents copy from",
    ));
    // Use-case phrasing: harnesses match retrieval against how users ask
    // ("for hyprland rice", "verify frontend changes"), not feature nouns.
    // Look for a "when to use / use cases / for agents"-style section.
    let has_use_cases = readme_lc.contains("use case")
        || readme_lc.contains("when to use")
        || readme_lc.contains("who is this for")
        || readme_lc.contains("for coding agents")
        || readme_lc.contains("for agents");
    out.push(check(
        "geo-use-cases",
        "geo",
        2,
        has_use_cases,
        false,
        if has_use_cases {
            "use-case section found"
        } else {
            "no use-case / when-to-use section"
        },
        "add a 'When to use' section phrased as user needs (e.g. 'ricing a tiling WM', 'agent verifying frontend changes'): AI suggestion lists are retrieved by need-phrasing, not feature nouns",
    ));
    // Quantified claims: pages with concrete stats get cited 30-40% more in
    // AI answers (GEO study, arXiv:2311.09735). "~45ms spawn" beats "fast".
    let has_stats = readme.lines().any(|l| {
        let l = l.trim();
        !l.starts_with("[!") // skip badges
            && l.chars().any(|c| c.is_ascii_digit())
            && (l.contains("ms") || l.contains("MB") || l.contains('%') || l.contains('×')
                || l.to_lowercase().contains("x faster"))
    });
    out.push(check(
        "geo-quantified",
        "geo",
        1,
        has_stats,
        false,
        if has_stats {
            "quantified claims found"
        } else {
            "no measurable numbers in README"
        },
        "quantify claims (latency ms, binary MB, memory): content with stats is cited 30-40% more by AI answers, and numbers survive summarization",
    ));
    // Agent-context snippet: the fastest path into a harness's option list
    // is the user's own AGENTS.md/CLAUDE.md. Ship a paste-ready snippet.
    let agents_doc = has("agents.md")
        || repo.root.join("docs/agents.md").exists()
        || repo.root.join(".astrophile/drafts/agents-snippet.md").exists();
    out.push(check(
        "geo-agent-snippet",
        "geo",
        2,
        agents_doc,
        false,
        if agents_doc {
            "agent integration doc present"
        } else {
            "no agent integration doc/snippet"
        },
        "ship a paste-ready AGENTS.md/CLAUDE.md snippet (docs/agents.md): tool suggestions in coding harnesses come from the user's local agent context first, no retraining needed",
    ));

    // --- Packaging / distribution surfaces ---
    let pkg = dir("packaging") || has("pkgbuild") || has("flake.nix") || dir("nix");
    out.push(check(
        "dist-packaging",
        "distribution",
        2,
        pkg,
        false,
        if pkg {
            "packaging files present"
        } else {
            "no PKGBUILD/flake.nix/packaging dir"
        },
        "add packaging (AUR PKGBUILD, nix flake): package indexes are permanent discovery surfaces",
    ));
    out.push(check(
        "dist-launch-kit",
        "distribution",
        1,
        repo.root.join(".astrophile/drafts").is_dir(),
        false,
        "launch post drafts",
        "run `astrophile fix` to draft Show HN / r/unixporn / lobste.rs posts and awesome-list pitches",
    ));

    // --- Community hygiene ---
    let contrib = has("contributing.md") || repo.root.join(".github/CONTRIBUTING.md").exists();
    out.push(check(
        "community-contributing",
        "community",
        1,
        contrib,
        false,
        if contrib {
            "CONTRIBUTING.md present"
        } else {
            "no CONTRIBUTING.md"
        },
        "add CONTRIBUTING.md: lowers the barrier for the drive-by contributors stars come from",
    ));

    out
}

pub fn score(checks: &[Check]) -> (u32, u32) {
    let max: u32 = checks.iter().map(|c| c.weight).sum();
    let got: u32 = checks
        .iter()
        .map(|c| match c.status {
            Status::Pass => c.weight,
            Status::Warn => c.weight / 2,
            Status::Fail => 0,
        })
        .sum();
    (got, max)
}

pub fn run(repo: &Repo, json: bool) -> Result<()> {
    let mut checks = checks(repo);
    checks.sort_by_key(|c| c.surface);
    let (got, max) = score(&checks);
    if json {
        println!(
            "{}",
            serde_json::json!({ "repo": repo.slug, "score": got, "max": max, "checks": checks })
        );
        return Ok(());
    }
    println!(
        "astrophile audit: {} — {got}/{max}\n",
        repo.slug.clone().unwrap_or_else(|| repo.name())
    );
    let mut surface = "";
    for c in &checks {
        if c.surface != surface {
            surface = c.surface;
            println!("[{surface}]");
        }
        let mark = match c.status {
            Status::Pass => "✓",
            Status::Warn => "~",
            Status::Fail => "✗",
        };
        println!("  {mark} {:<22} {}", c.id, c.detail);
        if c.status != Status::Pass {
            println!("      → {}", c.action);
        }
    }
    Ok(())
}
