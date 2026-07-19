use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A local git repo plus its GitHub identity and cached metadata.
pub struct Repo {
    pub root: PathBuf,
    /// "owner/name" on GitHub, if a github.com remote exists.
    pub slug: Option<String>,
    pub gh: Option<GhMeta>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhMeta {
    #[serde(rename = "stargazerCount")]
    pub stars: u64,
    #[serde(rename = "forkCount")]
    pub forks: u64,
    pub description: Option<String>,
    #[serde(rename = "repositoryTopics", default, deserialize_with = "topics")]
    pub topics: Vec<String>,
    #[serde(rename = "latestRelease")]
    pub latest_release: Option<serde_json::Value>,
    #[serde(rename = "homepageUrl", deserialize_with = "empty_as_none", default)]
    pub homepage: Option<String>,
    #[serde(rename = "licenseInfo")]
    pub license: Option<serde_json::Value>,
}

fn empty_as_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let v: Option<String> = Option::deserialize(d)?;
    Ok(v.filter(|s| !s.trim().is_empty()))
}

fn topics<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    struct T {
        name: String,
    }
    let v: Option<Vec<T>> = Option::deserialize(d)?;
    Ok(v.unwrap_or_default().into_iter().map(|t| t.name).collect())
}

impl Repo {
    pub fn discover(path: &Path) -> Result<Self> {
        let root = path
            .canonicalize()
            .with_context(|| format!("no such path: {}", path.display()))?;
        if !root.join(".git").exists() {
            bail!("{} is not a git repo root", root.display());
        }
        let slug = github_slug(&root);
        let gh = slug.as_deref().and_then(gh_meta);
        Ok(Self { root, slug, gh })
    }

    pub fn name(&self) -> String {
        self.slug
            .as_deref()
            .and_then(|s| s.split('/').next_back())
            .map(str::to_string)
            .unwrap_or_else(|| {
                self.root
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
    }

    pub fn readme(&self) -> Option<String> {
        ["README.md", "README", "readme.md"]
            .iter()
            .find_map(|n| std::fs::read_to_string(self.root.join(n)).ok())
    }

    /// Files at repo root, lowercased, for existence checks.
    pub fn root_files(&self) -> Vec<String> {
        std::fs::read_dir(&self.root)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().to_lowercase())
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn github_slug(root: &Path) -> Option<String> {
    let out = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(root)
        .output()
        .ok()?;
    let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let rest = url
        .strip_prefix("git@github.com:")
        .or_else(|| url.split("github.com/").nth(1))?;
    let slug = rest.trim_end_matches(".git").trim_end_matches('/');
    (slug.split('/').count() == 2).then(|| slug.to_string())
}

fn gh_meta(slug: &str) -> Option<GhMeta> {
    let out = Command::new("gh")
        .args([
            "repo",
            "view",
            slug,
            "--json",
            "stargazerCount,forkCount,description,repositoryTopics,latestRelease,licenseInfo,homepageUrl",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

/// Run `gh api` and parse JSON. Returns None on any failure (offline, no auth).
pub fn gh_api(endpoint: &str) -> Option<serde_json::Value> {
    let out = Command::new("gh").args(["api", endpoint]).output().ok()?;
    out.status
        .success()
        .then(|| serde_json::from_slice(&out.stdout).ok())
        .flatten()
}
