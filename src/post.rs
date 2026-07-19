use crate::login::{curl, reddit_token};
use crate::creds::Creds;
use anyhow::{Context, Result, bail};

/// `astrophile post hn --title .. --url ..`
/// `astrophile post reddit --sub r --title .. [--url .. | --text ..]`
/// Uses credentials from `astrophile login`; fails with the fix if missing.
pub fn run(
    service: &str,
    title: &str,
    url: Option<&str>,
    text: Option<&str>,
    sub: Option<&str>,
) -> Result<()> {
    match service {
        "hn" => post_hn(title, url.context("hn posts need --url")?),
        "reddit" => post_reddit(
            sub.context("reddit posts need --sub")?,
            title,
            url,
            text,
        ),
        s => bail!("unknown service '{s}' (known: hn, reddit)"),
    }
}

fn post_hn(title: &str, url: &str) -> Result<()> {
    let user = Creds::get("hn", "username")
        .context("not logged in: run `astrophile login hn`")?;
    let pass = Creds::get("hn", "password")
        .context("not logged in: run `astrophile login hn`")?;

    let jar = std::env::temp_dir().join(format!("astrophile-hn-{}", std::process::id()));
    let jar_s = jar.to_str().unwrap();
    let _ = curl(&[
        "-sS", "-c", jar_s, "-o", "/dev/null",
        "--data-urlencode", &format!("acct={user}"),
        "--data-urlencode", &format!("pw={pass}"),
        "https://news.ycombinator.com/login",
    ]);
    let page = curl(&["-sS", "-b", jar_s, "https://news.ycombinator.com/submit"])?;
    let Some(fnid) = page
        .split("name=\"fnid\" value=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
    else {
        let _ = std::fs::remove_file(&jar);
        bail!("HN login failed: run `astrophile login hn` again");
    };
    curl(&[
        "-sS", "-b", jar_s, "-o", "/dev/null",
        "--data-urlencode", &format!("fnid={fnid}"),
        "--data-urlencode", "fnop=submit-page",
        "--data-urlencode", &format!("title={title}"),
        "--data-urlencode", &format!("url={url}"),
        "--data-urlencode", "text=",
        "https://news.ycombinator.com/r",
    ])?;
    let submitted = curl(&[
        "-sS", "-b", jar_s,
        &format!("https://news.ycombinator.com/submitted?id={user}"),
    ])?;
    let _ = std::fs::remove_file(&jar);
    let item = submitted
        .split("item?id=")
        .nth(1)
        .and_then(|s| s.split(['"', '&']).next())
        .context("submitted, but could not find the item id; check your submissions page")?;
    println!("submitted: https://news.ycombinator.com/item?id={item}");
    println!("NOW: post your first comment there and answer everything for 3 hours.");
    Ok(())
}

fn post_reddit(sub: &str, title: &str, url: Option<&str>, text: Option<&str>) -> Result<()> {
    let (token, ua) = reddit_token()?;
    let (kind, payload) = match (url, text) {
        (Some(u), None) => ("link", format!("url={u}")),
        (None, Some(t)) => ("self", format!("text={t}")),
        _ => bail!("pass exactly one of --url or --text"),
    };
    let out = curl(&[
        "-sS", "-A", &ua, "-H", &format!("Authorization: bearer {token}"),
        "--data-urlencode", &format!("sr={sub}"),
        "--data-urlencode", &format!("title={title}"),
        "--data-urlencode", &format!("kind={kind}"),
        "--data-urlencode", "api_type=json",
        "--data-urlencode", &payload,
        "https://oauth.reddit.com/api/submit",
    ])?;
    let v: serde_json::Value = serde_json::from_str(&out)?;
    let errors = &v["json"]["errors"];
    if errors.as_array().is_some_and(|a| !a.is_empty()) {
        bail!("reddit rejected the post: {errors}");
    }
    let posted = v["json"]["data"]["url"].as_str().unwrap_or("(no url returned)");
    println!("posted: {posted}");
    println!("NOW: answer every comment for the first 3 hours.");
    Ok(())
}
