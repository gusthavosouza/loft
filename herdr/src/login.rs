//! `loft-herdr login <url>`: signs in to a Loft that asks for it (a hosted one), the way `gh auth login` does.
//!
//! The Loft's 401 names its sign-in page on the control plane (`…/open/<machine>?next=…`). This listens on
//! 127.0.0.1, opens `…/open/<machine>/connect?port=&state=` in the browser, and waits: once the person clicks
//! Allow there, the browser brings a one-time handoff to this listener. The handoff is traded at the Loft's own
//! `/_loft/session` for its session cookie, which goes into `lofts.json` next to the Loft's address.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

use crate::config;

const WAIT: Duration = Duration::from_secs(300);

pub enum Outcome {
    AlreadyIn,
    SignedIn,
}

pub fn login(url: &str, quiet_browser: bool) -> Result<Outcome> {
    let url = config::normalize(url);
    let sign_in = match needs_sign_in(&url)? {
        None => return Ok(Outcome::AlreadyIn),
        Some(s) => s,
    };
    let connect = connect_url(&sign_in)?;

    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let state = random_state()?;
    let page = format!("{connect}?app=Herdr&port={port}&state={state}");
    println!("Opening the browser to connect to {url}. If it doesn't open, go to:\n  {page}");
    if !quiet_browser {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let _ = std::process::Command::new(opener).arg(&page).spawn();
    }

    let handoff = wait_for_handoff(&listener, &state)?;
    let cookie = trade(&url, &handoff)?;
    save_cookie(&url, &cookie)?;
    Ok(Outcome::SignedIn)
}

/// None when the Loft answers already (no sign-in, or the saved cookie is good); else its sign-in page.
fn needs_sign_in(url: &str) -> Result<Option<String>> {
    let http = ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).user_agent("loft-herdr").build();
    let mut req = http.get(&format!("{url}/api/agents")).set("accept", "application/json");
    if let Some(c) = config::cookie(url) {
        req = req.set("cookie", &c);
    }
    match req.call() {
        Ok(_) => Ok(None),
        Err(ureq::Error::Status(401, r)) => {
            let v: Value = serde_json::from_str(&r.into_string().unwrap_or_default()).unwrap_or(Value::Null);
            v.get("sign_in").and_then(|s| s.as_str()).map(|s| Some(s.to_string())).ok_or_else(|| anyhow!("{url} refused the request and says nothing about signing in"))
        }
        Err(ureq::Error::Status(code, _)) => bail!("{url} answered {code}"),
        Err(e) => bail!("can't reach {url}: {e}"),
    }
}

/// `https://cp/open/<machine>?next=/x` → `https://cp/open/<machine>/connect`.
pub fn connect_url(sign_in: &str) -> Result<String> {
    let base = sign_in.split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
    let (origin, path) = base.split_once("://").map(|(s, rest)| (s, rest)).ok_or_else(|| anyhow!("odd sign-in address: {sign_in}"))?;
    let (host, path) = path.split_once('/').ok_or_else(|| anyhow!("odd sign-in address: {sign_in}"))?;
    let machine = path.strip_prefix("open/").filter(|m| !m.is_empty() && !m.contains('/')).ok_or_else(|| anyhow!("odd sign-in address: {sign_in}"))?;
    if origin != "https" && !(origin == "http" && (host.starts_with("localhost") || host.starts_with("127.0.0.1"))) {
        bail!("the sign-in page isn't https: {sign_in}");
    }
    Ok(format!("{origin}://{host}/open/{machine}/connect"))
}

fn random_state() -> Result<String> {
    let mut b = [0u8; 24];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Waits for the browser's `GET /callback?t=…&state=…`; anything else gets a 404 and waiting goes on.
fn wait_for_handoff(listener: &TcpListener, state: &str) -> Result<String> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + WAIT;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(t) = answer(stream, state) {
                    return Ok(t);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() > deadline {
                    bail!("no answer from the browser in {} minutes", WAIT.as_secs() / 60);
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(e) => return Err(e.into()),
        }
    }
}

fn answer(mut stream: TcpStream, state: &str) -> Option<String> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).ok()?;
    let target = line.split_whitespace().nth(1).unwrap_or("");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let param = |k: &str| query.split('&').find_map(|p| p.strip_prefix(&format!("{k}="))).map(decode);
    let ok = path == "/callback" && param("state").as_deref() == Some(state);
    let t = param("t").filter(|t| ok && !t.is_empty());
    let (status, body) = if t.is_some() {
        ("200 OK", "<h1>Connected</h1><p>You can close this tab and go back to Herdr.</p>")
    } else {
        ("404 Not Found", "<h1>Not this</h1><p>This isn't the answer loft-herdr is waiting for.</p>")
    };
    let html = format!(
        "<!doctype html><meta charset=utf-8><title>loft-herdr</title><body style=\"font:15px system-ui;background:#08090a;color:#e8e8e8;display:grid;place-items:center;min-height:90vh\"><div>{body}</div>"
    );
    let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{html}", html.len());
    t
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                if let Ok(x) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(x);
                    i += 3;
                    continue;
                }
                out.push(b'%');
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The session cookie's names: `__Host-loft_session` now (loft-gate), `loft_session` from gates before it.
const SESSION_COOKIES: [&str; 2] = ["__Host-loft_session", "loft_session"];

/// The `name=value` of the session cookie in a `Set-Cookie` header, if that's what it sets (and not to empty).
fn session_cookie(set_cookie: &str) -> Option<String> {
    let kv = set_cookie.split(';').next()?.trim();
    let (name, value) = kv.split_once('=')?;
    (SESSION_COOKIES.contains(&name) && !value.is_empty()).then(|| kv.to_string())
}

/// Trades the handoff at the Loft's `/_loft/session` for its session cookie. The answer is a 303 to the Loft's
/// page, carrying the cookie; it isn't followed.
fn trade(url: &str, handoff: &str) -> Result<String> {
    let http = ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(20)).user_agent("loft-herdr").build();
    let res = match http.get(&format!("{url}/_loft/session")).query("t", handoff).query("next", "/").call() {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => bail!("the Loft refused the sign-in ({code}): {}", r.into_string().unwrap_or_default()),
        Err(e) => bail!("can't reach {url}: {e}"),
    };
    res.all("set-cookie")
        .into_iter()
        .find_map(session_cookie)
        .ok_or_else(|| anyhow!("the Loft didn't hand out a session (it answered {})", res.status()))
}

/// Puts the cookie on this Loft's entry in `lofts.json` (adding the entry if it isn't there), keeping the rest.
fn save_cookie(url: &str, cookie: &str) -> Result<()> {
    let file = config::dir().join("lofts.json");
    let mut v: Value = std::fs::read_to_string(&file).ok().and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_else(|| json!({ "lofts": [] }));
    if !v.get("lofts").is_some_and(|l| l.is_array()) {
        v["lofts"] = json!([]);
    }
    let lofts = v["lofts"].as_array_mut().expect("array");
    match lofts.iter_mut().find(|l| l.get("url").and_then(|u| u.as_str()).is_some_and(|u| config::normalize(u) == url)) {
        Some(l) => l["cookie"] = json!(cookie),
        None => {
            let name = url.split("://").nth(1).unwrap_or(url).split('.').next().unwrap_or(url).to_string();
            lofts.push(json!({ "name": name, "url": url, "cookie": cookie }));
        }
    }
    std::fs::create_dir_all(config::dir())?;
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&v)? + "\n")?;
    std::fs::rename(&tmp, &file)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_session_cookie_by_either_name() {
        assert_eq!(session_cookie("__Host-loft_session=abc; Path=/; HttpOnly; Secure; SameSite=Lax").as_deref(), Some("__Host-loft_session=abc"));
        assert_eq!(session_cookie("loft_session=abc; Path=/").as_deref(), Some("loft_session=abc"));
        assert_eq!(session_cookie("__Host-loft_session=; Path=/; Max-Age=0"), None);
        assert_eq!(session_cookie("__Host-loft_frame=abc; Path=/"), None);
        assert_eq!(session_cookie("xloft_session=abc"), None);
    }

    #[test]
    fn finds_the_connect_page_from_the_sign_in_page() {
        assert_eq!(connect_url("https://app.get-loft.com/open/m_wBljGX?next=/api/agents").unwrap(), "https://app.get-loft.com/open/m_wBljGX/connect");
        assert_eq!(connect_url("http://localhost:3000/open/m_1").unwrap(), "http://localhost:3000/open/m_1/connect");
        for bad in ["http://evil.example/open/m_1", "https://app/x/m_1", "https://app/open/", "nonsense"] {
            assert!(connect_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn decodes_query_values() {
        assert_eq!(decode("a%2Eb%20c+d"), "a.b c d");
        assert_eq!(decode("100%"), "100%");
    }
}
