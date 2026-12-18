//! Shared HTTP and cache helpers for the deck builder's online data (prices, tournament decks).

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Who's asking, honestly: no browser disguise (sites that only serve browsers get told no and we stop).
pub fn user_agent() -> String {
    format!("riftbound-sim/{} (personal Riftbound practice app)", env!("CARGO_PKG_VERSION"))
}

/// What a request got back, whatever the status: enough to say why a site said no.
#[derive(Clone, Debug, Default)]
pub struct Got {
    pub status: u16,
    pub body: String,
    /// the `server` header ("cloudflare"...)
    pub server: String,
    /// Cloudflare answered with a browser check (a page only a real browser can pass)
    pub challenge: bool,
    pub ms: u64,
}

/// One GET, any status. `Err` only when no answer came back at all (no network, timeout, DNS).
/// A timeout, a dropped connection or a 502/503/504 (without a browser check) is tried once more
/// after a short pause; refusals (403, 429) are never retried.
pub fn fetch(url: &str) -> Result<Got, String> {
    let once = || -> Result<Got, String> {
        let t = std::time::Instant::now();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(25)))
            .http_status_as_error(false)
            .build()
            .into();
        let resp = agent
            .get(url)
            .header("User-Agent", &user_agent())
            .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,application/json;q=0.8,*/*;q=0.5")
            .header("Accept-Language", "en-US,en;q=0.9")
            .call()
            .map_err(|e| short_err(url, &e.to_string()))?;
        let status = resp.status().as_u16();
        let hdr = |n: &str| resp.headers().get(n).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let (server, mitigated) = (hdr("server"), hdr("cf-mitigated"));
        let mut body = resp.into_body();
        let text = body.with_config().limit(16 << 20).read_to_string().unwrap_or_default();
        let challenge = is_challenge(status, &mitigated, &text);
        Ok(Got { status, body: text, server, challenge, ms: t.elapsed().as_millis() as u64 })
    };
    let first = once();
    let again = match &first {
        Err(e) => !e.contains("couldn't find the site") && !e.contains("couldn't connect"),
        Ok(g) => matches!(g.status, 502..=504) && !g.challenge,
    };
    if again && !cfg!(test) {
        std::thread::sleep(Duration::from_millis(1500));
        return once();
    }
    first
}

/// A Cloudflare browser check rather than the page.
pub fn is_challenge(status: u16, mitigated: &str, body: &str) -> bool {
    mitigated.eq_ignore_ascii_case("challenge")
        || ((status == 403 || status == 503)
            && (body.contains("challenge-platform")
                || body.contains("<title>Just a moment")
                || body.contains("Attention Required! | Cloudflare")))
}

/// Why a status isn't a page, in a sentence.
pub fn describe(url: &str, g: &Got) -> String {
    let host = url.split('/').nth(2).unwrap_or(url);
    match g.status {
        200..=299 => format!("{host}: ok"),
        403 if g.challenge => format!("{host} asks for a browser check (Cloudflare), which apps can't pass (403)"),
        403 => format!("{host} refused the request (403)"),
        404 => format!("{host}: page not found (404)"),
        429 => format!("{host} is rate-limiting requests (429)"),
        503 if g.challenge => format!("{host} asks for a browser check (Cloudflare, 503)"),
        s if s >= 500 => format!("{host} is having trouble ({s})"),
        s => format!("{host} answered {s}"),
    }
}

pub fn get_text(url: &str) -> Result<String, String> {
    let g = fetch(url)?;
    if (200..300).contains(&g.status) {
        Ok(g.body)
    } else {
        Err(describe(url, &g))
    }
}

fn short_err(url: &str, e: &str) -> String {
    let host = url.split('/').nth(2).unwrap_or(url);
    let l = e.to_lowercase();
    if e.contains("403") {
        format!("{host} refused the request (403)")
    } else if e.contains("429") {
        format!("{host} is rate-limiting requests (429)")
    } else if ["dns", "resolve", "lookup address", "not known", "no such host"].iter().any(|k| l.contains(k)) {
        format!("{host}: couldn't find the site (no internet, or DNS)")
    } else if l.contains("refused") || l.contains("unreachable") {
        format!("{host}: couldn't connect (no internet?)")
    } else if l.contains("timeout") || l.contains("timed out") {
        format!("{host}: no answer in 30 s")
    } else {
        format!("{host}: {e}")
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn cache_path(file: &str) -> PathBuf {
    if let Ok(d) = std::env::var("RB_NET_DIR") {
        return PathBuf::from(d).join(file);
    }
    crate::library::data_dir().join(file)
}

pub fn write_cache(file: &str, s: &str) {
    let p = cache_path(file);
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = p.with_extension("part");
    if std::fs::write(&tmp, s).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
}

/// "3 h ago", "2 d ago".
pub fn ago(t: u64) -> String {
    let s = now().saturating_sub(t);
    if s < 90 {
        "just now".into()
    } else if s < 5400 {
        format!("{} min ago", s / 60)
    } else if s < 172_800 {
        format!("{} h ago", s / 3600)
    } else {
        format!("{} d ago", s / 86_400)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn errors_read_as_sentences() {
        assert_eq!(
            super::short_err(
                "https://piltoverarchive.com/x",
                "io: failed to lookup address information: Name or service not known"
            ),
            "piltoverarchive.com: couldn't find the site (no internet, or DNS)"
        );
        assert!(super::short_err("https://a.com/", "Connection refused (os error 111)").contains("couldn't connect"));
        assert!(super::short_err("https://a.com/", "timed out reading response").contains("no answer"));
    }
}
