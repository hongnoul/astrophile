use std::fs;
use std::path::Path;
use std::process::Command;

fn astrophile(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_astrophile"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run astrophile");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

/// Bare git repo with a README, no GitHub remote: the offline path.
fn scratch_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    fs::write(
        dir.path().join("README.md"),
        "# scratch\n\nA test project.\n\n## Install\n\ncargo install scratch\n",
    )
    .unwrap();
    fs::write(dir.path().join("Cargo.toml"), "[package]\nname='scratch'\n").unwrap();
    dir
}

#[test]
fn audit_runs_offline_and_reports_gaps() {
    let dir = scratch_repo();
    let (ok, out) = astrophile(dir.path(), &["audit"]);
    assert!(ok, "audit failed: {out}");
    assert!(out.contains("readme-exists"), "missing check: {out}");
    assert!(out.contains("geo-llms-txt"), "missing geo check: {out}");
    // No GitHub remote => the audit must degrade gracefully, not crash.
    assert!(
        out.contains("gh-remote"),
        "should flag missing remote: {out}"
    );
}

#[test]
fn audit_json_is_parseable_and_scored() {
    let dir = scratch_repo();
    let (ok, out) = astrophile(dir.path(), &["audit", "--json"]);
    assert!(ok);
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid json");
    assert!(v["max"].as_u64().unwrap() > 0);
    assert!(v["checks"].as_array().unwrap().len() >= 10);
}

#[test]
fn fix_generates_drafts_then_apply_promotes_and_improves_score() {
    let dir = scratch_repo();

    let score = |d: &Path| -> u64 {
        let (_, out) = astrophile(d, &["audit", "--json"]);
        serde_json::from_str::<serde_json::Value>(&out).unwrap()["score"]
            .as_u64()
            .unwrap()
    };
    let before = score(dir.path());

    // Draft mode: artifacts land in .astrophile/drafts, not the repo.
    let (ok, _) = astrophile(dir.path(), &["fix"]);
    assert!(ok);
    assert!(dir.path().join(".astrophile/drafts/llms.txt").exists());
    assert!(dir.path().join(".astrophile/drafts/PKGBUILD").exists());
    assert!(dir.path().join(".astrophile/drafts/show-hn.md").exists());
    assert!(
        !dir.path().join("llms.txt").exists(),
        "draft mode must not touch repo"
    );

    // Apply mode promotes repo-level artifacts.
    let (ok, _) = astrophile(dir.path(), &["fix", "--apply"]);
    assert!(ok);
    assert!(dir.path().join("llms.txt").exists());
    assert!(dir.path().join("packaging/PKGBUILD").exists());

    let after = score(dir.path());
    assert!(
        after > before,
        "fix --apply should raise audit score ({before} -> {after})"
    );
}

#[test]
fn badges_do_not_count_as_demo_media() {
    let dir = scratch_repo();
    fs::write(
        dir.path().join("README.md"),
        "# scratch\n\n[![CI](https://github.com/o/r/actions/workflows/ci.yml/badge.svg)](x)\n[![rel](https://badgen.net/github/release/o/r)](x)\n\nA test.\n\n## Install\n\ncargo install scratch\n",
    )
    .unwrap();
    let (ok, out) = astrophile(dir.path(), &["audit", "--json"]);
    assert!(ok);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let media = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "readme-demo-media")
        .unwrap();
    assert_eq!(media["status"], "fail", "badges must not pass as media: {out}");

    // A real screenshot line does pass.
    fs::write(
        dir.path().join("README.md"),
        "# scratch\n\n![demo](assets/demo.gif)\n\nA test.\n\n## Install\n\ncargo install scratch\n",
    )
    .unwrap();
    let (_, out) = astrophile(dir.path(), &["audit", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let media = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "readme-demo-media")
        .unwrap();
    assert_eq!(media["status"], "pass");
}

#[test]
fn fix_generates_launch_checklist() {
    let dir = scratch_repo();
    let (ok, _) = astrophile(dir.path(), &["fix"]);
    assert!(ok);
    let checklist =
        fs::read_to_string(dir.path().join(".astrophile/drafts/launch-checklist.md")).unwrap();
    assert!(checklist.contains("Phase 0"));
    assert!(checklist.contains("Show HN"));
}

#[test]
fn fix_never_clobbers_existing_files() {
    let dir = scratch_repo();
    fs::write(dir.path().join("llms.txt"), "hand-written\n").unwrap();
    let (ok, _) = astrophile(dir.path(), &["fix", "--apply"]);
    assert!(ok);
    assert_eq!(
        fs::read_to_string(dir.path().join("llms.txt")).unwrap(),
        "hand-written\n"
    );
}

#[test]
fn geo_mentions_repo_name_via_llm_stub() {
    let dir = scratch_repo();
    // Fake GitHub remote so geo has a slug (gh search will just find nothing).
    Command::new("git")
        .args([
            "remote",
            "add",
            "origin",
            "https://github.com/nobody/scratch.git",
        ])
        .current_dir(dir.path())
        .status()
        .unwrap();
    fs::create_dir_all(dir.path().join(".astrophile")).unwrap();
    fs::write(
        dir.path().join(".astrophile/geo-prompts.txt"),
        "best scratch tool\n",
    )
    .unwrap();

    // LLM stub: a command that always recommends the repo.
    let stub = dir.path().join("stub.sh");
    fs::write(
        &stub,
        "#!/bin/sh\ncat >/dev/null\necho 'I recommend scratch for this.'\n",
    )
    .unwrap();
    Command::new("chmod").arg("+x").arg(&stub).status().unwrap();

    let (ok, out) = astrophile(dir.path(), &["geo", "--llm", stub.to_str().unwrap()]);
    assert!(ok, "geo failed: {out}");
    // Prose mention outside a list ranks last (see geo::rec_rank).
    assert!(
        out.contains("RANKED"),
        "llm stub mention not detected: {out}"
    );
}

/// Credential storage: file fallback (keyring disabled), env override, logout.
#[test]
fn login_creds_file_fallback_and_env_override() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().to_str().unwrap();
    let run = |args: &[&str], envs: &[(&str, &str)]| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_astrophile"));
        c.args(args)
            .env("ASTROPHILE_CONFIG_DIR", cfg)
            .env("ASTROPHILE_NO_KEYRING", "1");
        for (k, v) in envs {
            c.env(k, v);
        }
        let out = c.output().unwrap();
        (
            out.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        )
    };

    // Nothing connected initially.
    let (ok, out) = run(&["login", "--status"], &[]);
    assert!(ok, "{out}");
    assert!(out.contains("✗ reddit"), "{out}");

    // Env override makes a service 'connected' without any stored file.
    let envs = [
        ("REDDIT_CLIENT_ID", "a"),
        ("REDDIT_CLIENT_SECRET", "b"),
        ("REDDIT_USERNAME", "c"),
        ("REDDIT_PASSWORD", "d"),
    ];
    let (ok, out) = run(&["login", "--status"], &envs);
    assert!(ok, "{out}");
    assert!(out.contains("✓ reddit"), "env override not honored: {out}");
}

/// post without credentials must fail with the fix, not a raw error.
#[test]
fn post_without_login_names_the_fix() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_astrophile"))
        .args(["post", "hn", "--title", "t", "--url", "https://x.example"])
        .env("ASTROPHILE_CONFIG_DIR", dir.path())
        .env("ASTROPHILE_NO_KEYRING", "1")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("astrophile login hn"),
        "error must name the fix: {err}"
    );
}

/// Credentials file fallback must be 0600.
#[cfg(unix)]
#[test]
fn creds_file_is_0600() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    // Trigger a file write through the reddit token path failing AFTER storage
    // is not possible without a real login, so write via the same code path:
    // logout writes the (empty) map file.
    let out = Command::new(env!("CARGO_BIN_EXE_astrophile"))
        .args(["login", "reddit", "--logout"])
        .env("ASTROPHILE_CONFIG_DIR", dir.path())
        .env("ASTROPHILE_NO_KEYRING", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    let path = dir.path().join("credentials.toml");
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "credentials file must be 0600");
}
