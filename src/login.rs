use crate::creds::Creds;
use anyhow::{Context, Result, bail};
use std::io::Write;
use std::process::Command;

/// `astrophile login <service>`: interactive wizard that walks the one-time
/// setup, validates the credentials against the real service, and only then
/// stores them (keyring, else 0600 file). `astrophile login --status` lists
/// what's connected.
pub fn run(service: Option<&str>, status: bool, logout: bool) -> Result<()> {
    if status || service.is_none() {
        return print_status();
    }
    let service = service.unwrap();
    if logout {
        Creds::delete(service)?;
        println!("logged out of {service}");
        return Ok(());
    }
    match service {
        "reddit" => login_reddit(),
        "hn" => login_hn(),
        "aur" => login_aur(),
        s => bail!("unknown service '{s}' (known: reddit, hn, aur)"),
    }
}

fn print_status() -> Result<()> {
    for svc in ["reddit", "hn"] {
        let ok = Creds::have_all(svc);
        if ok {
            println!("  ✓ {svc:<8} connected");
        } else {
            println!("  ✗ {svc:<8} not connected (astrophile login {svc})");
        }
    }
    let aur = aur_ssh_works();
    println!(
        "  {} {:<8} {}",
        if aur { "✓" } else { "✗" },
        "aur",
        if aur { "SSH key linked" } else { "not linked (astrophile login aur)" }
    );
    Ok(())
}

// --- Reddit ---------------------------------------------------------------

fn login_reddit() -> Result<()> {
    println!("Reddit setup (one time, ~2 minutes):");
    println!("  1. A browser page will open: https://www.reddit.com/prefs/apps");
    println!("  2. Click 'create app' (bottom), choose type: script");
    println!("     name: anything · redirect uri: http://localhost:8080 (unused)");
    println!("  3. The CLIENT ID is the short string under the app name.");
    println!("     The SECRET is labelled 'secret'.\n");
    open_url("https://www.reddit.com/prefs/apps");

    let client_id = prompt("client id")?;
    let client_secret = prompt("client secret")?;
    let username = prompt("reddit username")?;
    let password = prompt_hidden("reddit password")?;

    print!("validating with reddit... ");
    std::io::stdout().flush()?;
    let ua = format!("astrophile:v{} (by /u/{username})", env!("CARGO_PKG_VERSION"));
    let out = curl(&[
        "-sS", "-A", &ua, "-u", &format!("{client_id}:{client_secret}"),
        "--data-urlencode", "grant_type=password",
        "--data-urlencode", &format!("username={username}"),
        "--data-urlencode", &format!("password={password}"),
        "https://www.reddit.com/api/v1/access_token",
    ])?;
    let v: serde_json::Value = serde_json::from_str(&out).unwrap_or_default();
    if v.get("access_token").and_then(|t| t.as_str()).is_none() {
        bail!("failed: {out}\nNothing was stored. Check the values and retry.");
    }
    println!("ok");

    for (k, val) in [
        ("client_id", &client_id),
        ("client_secret", &client_secret),
        ("username", &username),
        ("password", &password),
    ] {
        Creds::set("reddit", k, val)?;
    }
    println!("reddit connected as u/{username}");
    Ok(())
}

/// Reddit OAuth token from stored creds.
pub fn reddit_token() -> Result<(String, String)> {
    let need = |k: &str| {
        Creds::get("reddit", k)
            .with_context(|| format!("missing reddit {k}: run `astrophile login reddit`"))
    };
    let (id, secret) = (need("client_id")?, need("client_secret")?);
    let (user, pass) = (need("username")?, need("password")?);
    let ua = format!("astrophile:v{} (by /u/{user})", env!("CARGO_PKG_VERSION"));
    let out = curl(&[
        "-sS", "-A", &ua, "-u", &format!("{id}:{secret}"),
        "--data-urlencode", "grant_type=password",
        "--data-urlencode", &format!("username={user}"),
        "--data-urlencode", &format!("password={pass}"),
        "https://www.reddit.com/api/v1/access_token",
    ])?;
    let v: serde_json::Value = serde_json::from_str(&out)?;
    let tok = v["access_token"]
        .as_str()
        .with_context(|| format!("reddit auth failed ({out}): run `astrophile login reddit`"))?;
    Ok((tok.to_string(), ua))
}

// --- Hacker News ----------------------------------------------------------

fn login_hn() -> Result<()> {
    println!("Hacker News login (stored locally, used only to submit your posts):");
    let user = prompt("HN username")?;
    let pass = prompt_hidden("HN password")?;

    print!("validating with news.ycombinator.com... ");
    std::io::stdout().flush()?;
    if !hn_validate(&user, &pass)? {
        bail!("failed: bad credentials or HN is rate-limiting this IP. Nothing was stored.");
    }
    println!("ok");
    Creds::set("hn", "username", &user)?;
    Creds::set("hn", "password", &pass)?;
    println!("hn connected as {user}");
    Ok(())
}

pub fn hn_validate(user: &str, pass: &str) -> Result<bool> {
    let jar = tempfile_path("hn-jar")?;
    let _ = curl(&[
        "-sS", "-c", jar.to_str().unwrap(), "-o", "/dev/null",
        "--data-urlencode", &format!("acct={user}"),
        "--data-urlencode", &format!("pw={pass}"),
        "https://news.ycombinator.com/login",
    ]);
    let page = curl(&[
        "-sS", "-b", jar.to_str().unwrap(),
        "https://news.ycombinator.com/submit",
    ])?;
    let _ = std::fs::remove_file(&jar);
    Ok(page.contains("name=\"fnid\""))
}

// --- AUR ------------------------------------------------------------------

fn login_aur() -> Result<()> {
    let home = std::env::var("HOME").context("no HOME")?;
    let pubkey = ["id_ed25519.pub", "id_rsa.pub", "id_ecdsa.pub"]
        .iter()
        .map(|k| format!("{home}/.ssh/{k}"))
        .find(|p| std::path::Path::new(p).exists());

    if aur_ssh_works() {
        println!("AUR SSH already works: nothing to do.");
        return Ok(());
    }
    let Some(pubkey) = pubkey else {
        bail!("no SSH public key found in ~/.ssh. Generate one: ssh-keygen -t ed25519");
    };
    println!("AUR setup (one time):");
    println!("  1. A browser page will open: https://aur.archlinux.org/register");
    println!("     (or log in if you already have an account)");
    println!("  2. In 'My Account', paste this SSH public key:\n");
    println!("{}", std::fs::read_to_string(&pubkey)?.trim());
    println!();
    open_url("https://aur.archlinux.org/register");
    println!("Waiting for the key to be linked (checking every 10s, Ctrl-C to abort)...");
    for _ in 0..90 {
        if aur_ssh_works() {
            println!("AUR SSH works. You can now run aur-publish scripts.");
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(10));
    }
    bail!("timed out after 15 minutes: key not linked yet. Rerun when done.");
}

fn aur_ssh_works() -> bool {
    Command::new("ssh")
        .args([
            "-o", "BatchMode=yes",
            "-o", "ConnectTimeout=5",
            "-o", "StrictHostKeyChecking=accept-new",
            "aur@aur.archlinux.org", "help",
        ])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("Commands:"))
        .unwrap_or(false)
}

// --- helpers ----------------------------------------------------------------

fn prompt(label: &str) -> Result<String> {
    print!("{label}: ");
    std::io::stdout().flush()?;
    let mut s = String::new();
    std::io::stdin().read_line(&mut s)?;
    let s = s.trim().to_string();
    if s.is_empty() {
        bail!("{label} cannot be empty");
    }
    Ok(s)
}

fn prompt_hidden(label: &str) -> Result<String> {
    // stty-based hidden input: no extra dependency, terminal-only.
    print!("{label} (hidden): ");
    std::io::stdout().flush()?;
    let _ = Command::new("stty").arg("-echo").status();
    let mut s = String::new();
    let r = std::io::stdin().read_line(&mut s);
    let _ = Command::new("stty").arg("echo").status();
    println!();
    r?;
    let s = s.trim().to_string();
    if s.is_empty() {
        bail!("{label} cannot be empty");
    }
    Ok(s)
}

fn open_url(url: &str) {
    // Best effort: hwatu if present, else xdg-open. Never fail the wizard.
    for opener in ["hwatu", "xdg-open"] {
        if Command::new(opener)
            .arg(url)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return;
        }
    }
    println!("(could not open a browser; visit {url} manually)");
}

pub fn curl(args: &[&str]) -> Result<String> {
    let out = Command::new("curl").args(args).output().context("running curl")?;
    if !out.status.success() {
        bail!("curl failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn tempfile_path(prefix: &str) -> Result<std::path::PathBuf> {
    let dir = std::env::temp_dir();
    Ok(dir.join(format!("astrophile-{prefix}-{}", std::process::id())))
}
