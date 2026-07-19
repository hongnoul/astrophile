use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Credential storage with three layers:
///   1. Environment: ASTROPHILE_<SERVICE>_<KEY>, then <SERVICE>_<KEY> (CI override).
///   2. OS keyring via `secret-tool` (Secret Service), the default at rest.
///   3. Fallback: ~/.config/astrophile/credentials.toml with 0600 perms.
///
/// `set` validates nothing: callers must validate credentials BEFORE storing.
pub struct Creds;

impl Creds {
    pub fn get(service: &str, key: &str) -> Option<String> {
        let up = format!("{}_{}", service.to_uppercase(), key.to_uppercase());
        if let Ok(v) = std::env::var(format!("ASTROPHILE_{up}")) {
            return Some(v);
        }
        if let Ok(v) = std::env::var(&up) {
            return Some(v);
        }
        keyring_get(service, key).or_else(|| file_map().get(&file_key(service, key)).cloned())
    }

    pub fn set(service: &str, key: &str, value: &str) -> Result<()> {
        if keyring_set(service, key, value) {
            return Ok(());
        }
        // Keyring unavailable (headless, locked, no secret-tool): 0600 file.
        let mut map = file_map();
        map.insert(file_key(service, key), value.to_string());
        write_file_map(&map)?;
        eprintln!("note: OS keyring unavailable, stored in {} (0600)", file_path().display());
        Ok(())
    }

    pub fn delete(service: &str) -> Result<()> {
        for key in known_keys(service) {
            keyring_delete(service, key);
        }
        let mut map = file_map();
        map.retain(|k, _| !k.starts_with(&format!("{service}.")));
        write_file_map(&map)
    }

    /// Which of the service's keys are present (any layer)?
    pub fn have_all(service: &str) -> bool {
        known_keys(service)
            .iter()
            .all(|k| Self::get(service, k).is_some())
    }
}

pub fn known_keys(service: &str) -> &'static [&'static str] {
    match service {
        "reddit" => &["client_id", "client_secret", "username", "password"],
        "hn" => &["username", "password"],
        _ => &[],
    }
}

fn file_key(service: &str, key: &str) -> String {
    format!("{service}.{key}")
}

fn file_path() -> PathBuf {
    if let Ok(dir) = std::env::var("ASTROPHILE_CONFIG_DIR") {
        return PathBuf::from(dir).join("credentials.toml");
    }
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config")
        });
    base.join("astrophile/credentials.toml")
}

fn file_map() -> BTreeMap<String, String> {
    let Ok(text) = std::fs::read_to_string(file_path()) else {
        return BTreeMap::new();
    };
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            Some((k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        })
        .collect()
}

fn write_file_map(map: &BTreeMap<String, String>) -> Result<()> {
    let path = file_path();
    std::fs::create_dir_all(path.parent().unwrap())?;
    let body: String = map
        .iter()
        .map(|(k, v)| format!("{k} = \"{v}\"\n"))
        .collect();
    std::fs::write(&path, body).with_context(|| format!("writing {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn keyring_disabled() -> bool {
    std::env::var("ASTROPHILE_NO_KEYRING").is_ok()
}

fn keyring_get(service: &str, key: &str) -> Option<String> {
    if keyring_disabled() {
        return None;
    }
    let out = Command::new("secret-tool")
        .args(["lookup", "application", "astrophile", "cred", &file_key(service, key)])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

fn keyring_set(service: &str, key: &str, value: &str) -> bool {
    if keyring_disabled() {
        return false;
    }
    let Ok(mut child) = Command::new("secret-tool")
        .args([
            "store",
            "--label",
            &format!("astrophile {service}"),
            "application",
            "astrophile",
            "cred",
            &file_key(service, key),
        ])
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    use std::io::Write;
    if child
        .stdin
        .take()
        .and_then(|mut s| s.write_all(value.as_bytes()).ok())
        .is_none()
    {
        return false;
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
        && keyring_get(service, key).as_deref() == Some(value)
}

fn keyring_delete(service: &str, key: &str) {
    if keyring_disabled() {
        return;
    }
    let _ = Command::new("secret-tool")
        .args(["clear", "application", "astrophile", "cred", &file_key(service, key)])
        .stderr(Stdio::null())
        .status();
}
