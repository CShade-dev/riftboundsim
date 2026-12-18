//! Live content updates: newer card data, puzzles and bundled decks, downloaded in the background
//! and used from the next start, with no new app build. (Rules, scripts, the AI and the screens are
//! compiled code: those come with a new build, through SideStore on the iPhone; see the README.)
//!
//! A content set is a folder on the web (GitHub Pages, by default the one the app was built for):
//! `manifest.json` lists the files with their sizes and SHA-256, the set's version, the oldest app
//! version it needs, and a line of notes. The app keeps the set it has in `content/` in its data
//! folder; a download goes to `content.next/`, is checked file by file (hash, then that it reads and
//! keeps every card the app knows), and only then replaces `content/`. At start, the set in
//! `content/` is checked again and handed to the engine before anything reads the data; a set that
//! fails is moved to `content.bad/` and the bundled data is used.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// The address of the content set the app was built for (set by the build: GitHub Actions uses the
/// repository's Pages site). Can be changed in Updates.
pub const BUILT_URL: Option<&str> = option_env!("RB_CONTENT_URL");
/// The app's version (content may ask for at least some version).
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// When this app was built (Unix seconds; set by the build, 0 when unknown).
pub fn build_time() -> u64 {
    option_env!("RB_BUILD_TIME").and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}
/// A set the app already has newer data than (published before the app was built).
pub fn older_than_app(m: &Manifest) -> bool {
    build_time() > 0 && m.stamp > 0 && m.stamp <= build_time()
}
/// Files a set may carry.
pub const FILES: [&str; 4] = ["cards.json", "puzzles.json.z", "meta.json", "top.json"];
/// Check at most this often on its own (seconds).
const EVERY: u64 = 6 * 3600;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub version: u32,
    #[serde(default)]
    pub min_app: String,
    #[serde(default)]
    pub published: String,
    #[serde(default)]
    pub notes: String,
    /// When it was published (Unix seconds): a set published before this app was built is already
    /// in the app, so it's never used over the app's own newer data.
    #[serde(default)]
    pub stamp: u64,
    pub files: Vec<FileEntry>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FileEntry {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

/// Settings and the last check, kept in `content_state.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Saved {
    /// An address set in Updates (None: the one the app was built for).
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub last_check: u64,
    #[serde(default)]
    pub last_result: String,
}

fn dir() -> PathBuf {
    crate::library::data_dir().join("content")
}
fn next_dir() -> PathBuf {
    crate::library::data_dir().join("content.next")
}
fn bad_dir() -> PathBuf {
    crate::library::data_dir().join("content.bad")
}
fn state_path() -> PathBuf {
    crate::library::data_dir().join("content_state.json")
}

pub fn load_saved() -> Saved {
    std::fs::read_to_string(state_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
pub fn save(s: &Saved) {
    let _ = crate::library::write_atomic(&state_path(), &serde_json::to_string_pretty(s).unwrap_or_default());
}
/// The address in use: the one set in Updates, else the one the app was built for.
pub fn url(s: &Saved) -> Option<String> {
    s.url.clone().filter(|u| !u.trim().is_empty()).or_else(|| BUILT_URL.map(String::from))
}

/// "0.5.0" < "0.10.0".
pub fn version_lt(a: &str, b: &str) -> bool {
    let p = |s: &str| -> Vec<u32> { s.trim().split('.').map(|x| x.parse().unwrap_or(0)).collect() };
    p(a) < p(b)
}
pub fn sha256_hex(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// Read a set from a folder: every file listed is there with the right size and hash, it's for this
/// app version, and the engine's checks pass. Returns the manifest and the files' bytes.
pub fn read_set(d: &std::path::Path) -> Result<(Manifest, Vec<(String, Vec<u8>)>), String> {
    let m: Manifest = serde_json::from_str(
        &std::fs::read_to_string(d.join("manifest.json")).map_err(|e| format!("no manifest ({e})"))?,
    )
    .map_err(|e| format!("the manifest doesn't read ({e})"))?;
    if !m.min_app.is_empty() && version_lt(APP_VERSION, &m.min_app) {
        return Err(format!("needs app {} or newer (this is {APP_VERSION})", m.min_app));
    }
    let mut files = vec![];
    for f in &m.files {
        if !FILES.contains(&f.name.as_str()) {
            continue;
        } // newer apps may know more files
        let b = std::fs::read(d.join(&f.name)).map_err(|e| format!("{} is missing ({e})", f.name))?;
        if b.len() as u64 != f.size || sha256_hex(&b) != f.sha256 {
            return Err(format!("{} is damaged", f.name));
        }
        files.push((f.name.clone(), b));
    }
    let get = |n: &str| files.iter().find(|x| x.0 == n).map(|x| x.1.as_slice());
    let s = |n: &str| get(n).map(|b| std::str::from_utf8(b).map_err(|_| format!("{n} isn't text"))).transpose();
    rb_engine::content::check(s("cards.json")?, get("puzzles.json.z"), s("meta.json")?, s("top.json")?)?;
    Ok((m, files))
}

/// At start, before anything reads the card data: use the downloaded set if it's good. Returns
/// its manifest, or why it was set aside (None, None when there's no set).
pub fn load_at_start() -> (Option<Manifest>, Option<String>) {
    if cfg!(test) && std::env::var_os("RB_CONTENT_TEST").is_none() {
        return (None, None);
    }
    let d = dir();
    if !d.join("manifest.json").exists() {
        return (None, None);
    }
    match read_set(&d) {
        // an app update came after it: the app's own data is newer
        Ok((m, _)) if older_than_app(&m) => {
            remove();
            (None, None)
        }
        Ok((m, files)) => {
            let leak_s = |n: &str| {
                files
                    .iter()
                    .find(|x| x.0 == n)
                    .and_then(|x| String::from_utf8(x.1.clone()).ok())
                    .map(|s| &*Box::leak(s.into_boxed_str()))
            };
            let leak_b = |n: &str| files.iter().find(|x| x.0 == n).map(|x| &*Box::leak(x.1.clone().into_boxed_slice()));
            let ok = rb_engine::content::set(rb_engine::content::Overrides {
                version: m.version,
                cards: leak_s("cards.json"),
                puzzles: leak_b("puzzles.json.z"),
                meta: leak_s("meta.json"),
                top: leak_s("top.json"),
            });
            if ok {
                (Some(m), None)
            } else {
                (None, None)
            }
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(bad_dir());
            let _ = std::fs::rename(&d, bad_dir());
            (None, Some(format!("The downloaded content {e}, so the content that came with the app is in use.")))
        }
    }
}

/// What a check found.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    /// Nothing newer than `have`.
    UpToDate(u32),
    /// Downloaded and ready from the next start.
    Downloaded(Manifest),
    /// Newer, but it needs a newer app.
    NeedsApp(Manifest),
}

fn get(url: &str) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent =
        ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(40))).build().into();
    let mut r = agent
        .get(url)
        .header("User-Agent", "riftbound-sim (content update)")
        .call()
        .map_err(|e| format!("couldn't reach {url} ({e})"))?;
    r.body_mut().with_config().limit(64 << 20).read_to_vec().map_err(|e| format!("couldn't download {url} ({e})"))
}
/// The folder a manifest's files sit in.
fn base_of(url: &str) -> String {
    match url.rfind('/') {
        Some(i) => url[..=i].to_string(),
        None => format!("{url}/"),
    }
}

/// Look for a newer set at `url` (the manifest's address) than version `have` (the one in use or
/// already downloaded), and download it if there is one. Blocking: run it off the UI thread.
pub fn check(url: &str, have: u32) -> Result<Found, String> {
    let m: Manifest =
        serde_json::from_slice(&get(url)?).map_err(|e| format!("the manifest at {url} doesn't read ({e})"))?;
    if m.version <= have || older_than_app(&m) {
        return Ok(Found::UpToDate(have));
    }
    if !m.min_app.is_empty() && version_lt(APP_VERSION, &m.min_app) {
        return Ok(Found::NeedsApp(m));
    }
    let nd = next_dir();
    let _ = std::fs::remove_dir_all(&nd);
    std::fs::create_dir_all(&nd).map_err(|e| e.to_string())?;
    let base = base_of(url);
    for f in &m.files {
        if !FILES.contains(&f.name.as_str()) {
            continue;
        }
        if f.name.contains('/') || f.name.contains("..") {
            return Err(format!("bad file name {}", f.name));
        }
        let b = get(&format!("{base}{}", f.name))?;
        std::fs::write(nd.join(&f.name), &b).map_err(|e| e.to_string())?;
    }
    std::fs::write(nd.join("manifest.json"), serde_json::to_string_pretty(&m).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    // checked as it would be at start, before it replaces anything
    if let Err(e) = read_set(&nd) {
        let _ = std::fs::remove_dir_all(&nd);
        return Err(format!("version {} didn't pass its checks: {e}", m.version));
    }
    let d = dir();
    let old = crate::library::data_dir().join("content.old");
    let _ = std::fs::remove_dir_all(&old);
    if d.exists() {
        std::fs::rename(&d, &old).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&nd, &d).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&old);
    Ok(Found::Downloaded(m))
}

/// Go back to the content that came with the app (from the next start).
pub fn remove() {
    let _ = std::fs::remove_dir_all(dir());
    let _ = std::fs::remove_dir_all(next_dir());
}

/// The app's live-content state: what's in use, what's downloaded for next time, and a check running
/// in the background.
pub struct Live {
    /// In use now (None: what came with the app).
    pub in_use: Option<Manifest>,
    /// Downloaded this session, used from the next start.
    pub pending: Option<Manifest>,
    /// Gone back to the bundled content (from the next start).
    pub removed: bool,
    pub saved: Saved,
    /// A check in progress: its result lands here.
    pub job: Option<Arc<Mutex<Option<Result<Found, String>>>>>,
    /// Started by hand (say what it found even when there's nothing new).
    pub by_hand: bool,
}
impl Live {
    pub fn new(in_use: Option<Manifest>) -> Live {
        Live { in_use, pending: None, removed: false, saved: load_saved(), job: None, by_hand: false }
    }
    /// The version a check compares against.
    pub fn have(&self) -> u32 {
        self.pending.as_ref().or(self.in_use.as_ref()).map_or(0, |m| m.version)
    }
    pub fn running(&self) -> bool {
        self.job.is_some()
    }
    /// Start a check in the background (if there's an address and one isn't running).
    pub fn start(&mut self, by_hand: bool) -> bool {
        if self.job.is_some() {
            return false;
        }
        let Some(u) = url(&self.saved) else { return false };
        let slot = Arc::new(Mutex::new(None));
        let out = slot.clone();
        let have = self.have();
        std::thread::spawn(move || {
            let r = check(&u, have);
            *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
        });
        self.job = Some(slot);
        self.by_hand = by_hand;
        true
    }
    /// The automatic check at start: when there's an address and the last one was a while ago.
    pub fn start_if_due(&mut self, now_secs: u64) {
        if std::env::var_os("RB_NO_CONTENT_CHECK").is_some() || cfg!(test) {
            return;
        }
        if now_secs.saturating_sub(self.saved.last_check) >= EVERY {
            self.start(false);
        }
    }
    /// A finished check's result (once), recorded in the saved state.
    pub fn poll(&mut self, now_secs: u64) -> Option<Result<Found, String>> {
        let r = self.job.as_ref()?.lock().unwrap_or_else(|e| e.into_inner()).take()?;
        self.job = None;
        self.saved.last_check = now_secs;
        self.saved.last_result = match &r {
            Ok(Found::UpToDate(v)) => {
                if *v == 0 {
                    "Up to date".into()
                } else {
                    format!("Up to date (version {v})")
                }
            }
            Ok(Found::Downloaded(m)) => format!("Downloaded version {}", m.version),
            Ok(Found::NeedsApp(m)) => format!("Version {} needs app {} or newer", m.version, m.min_app),
            Err(e) => format!("Couldn't check: {e}"),
        };
        if let Ok(Found::Downloaded(m)) = &r {
            self.pending = Some(m.clone());
            self.removed = false;
        }
        save(&self.saved);
        Some(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A set made from the bundled data (cards, puzzles, meta and top), in `d`, with a version.
    fn make_set(d: &std::path::Path, version: u32, min_app: &str) -> Manifest {
        std::fs::create_dir_all(d).unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let files = [
            ("cards.json", root.join("crates/engine/data/cards.json")),
            ("puzzles.json.z", root.join("crates/engine/data/puzzles.json.z")),
            ("meta.json", root.join("decks/meta/manifest.json")),
            ("top.json", root.join("decks/top/manifest.json")),
        ];
        let mut v = vec![];
        for (n, src) in files {
            let b = std::fs::read(src).unwrap();
            std::fs::write(d.join(n), &b).unwrap();
            v.push(FileEntry { name: n.into(), size: b.len() as u64, sha256: sha256_hex(&b) });
        }
        let m = Manifest {
            version,
            min_app: min_app.into(),
            published: "2026-12-17".into(),
            notes: "test".into(),
            stamp: 0,
            files: v,
        };
        std::fs::write(d.join("manifest.json"), serde_json::to_string(&m).unwrap()).unwrap();
        m
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(
            version_lt("0.5.0", "0.10.0")
                && version_lt("0.5.0", "0.5.1")
                && !version_lt("1.0.0", "0.9.9")
                && !version_lt("0.5.0", "0.5.0")
        );
    }
    #[test]
    fn a_good_set_reads_and_a_damaged_one_doesnt() {
        let d = std::env::temp_dir().join(format!("rb-content-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = make_set(&d, 3, "0.1.0");
        let (got, files) = read_set(&d).expect("reads");
        assert_eq!(got, m);
        assert_eq!(files.len(), 4);
        // a byte changed
        let mut b = std::fs::read(d.join("meta.json")).unwrap();
        b[10] ^= 1;
        std::fs::write(d.join("meta.json"), &b).unwrap();
        assert!(read_set(&d).unwrap_err().contains("damaged"));
        // for a newer app
        let _ = std::fs::remove_dir_all(&d);
        make_set(&d, 3, "99.0.0");
        assert!(read_set(&d).unwrap_err().contains("needs app"));
        // card data that drops a card the app knows
        let _ = std::fs::remove_dir_all(&d);
        make_set(&d, 3, "");
        let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(d.join("cards.json")).unwrap()).unwrap();
        v["cards"].as_array_mut().unwrap().remove(0);
        let b = serde_json::to_vec(&v).unwrap();
        std::fs::write(d.join("cards.json"), &b).unwrap();
        let mut m: Manifest = serde_json::from_str(&std::fs::read_to_string(d.join("manifest.json")).unwrap()).unwrap();
        for f in m.files.iter_mut() {
            if f.name == "cards.json" {
                f.size = b.len() as u64;
                f.sha256 = sha256_hex(&b);
            }
        }
        std::fs::write(d.join("manifest.json"), serde_json::to_string(&m).unwrap()).unwrap();
        assert!(read_set(&d).unwrap_err().contains("drops cards"));
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn a_check_downloads_a_newer_set_and_skips_an_older_one() {
        // a tiny web server for the set
        let site = std::env::temp_dir().join(format!("rb-content-site-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&site);
        make_set(&site, 7, "0.1.0");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let root = site.clone();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            for s in listener.incoming().flatten() {
                let mut s = s;
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").trim_start_matches('/').to_string();
                let body = std::fs::read(root.join(&path)).ok();
                let head = if body.is_some() { "200 OK" } else { "404 Not Found" };
                let body = body.unwrap_or_default();
                let _ = write!(s, "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            }
        });
        let url = format!("http://127.0.0.1:{port}/manifest.json");
        assert_eq!(check(&url, 7).unwrap(), Found::UpToDate(7), "not newer than what we have");
        match check(&url, 2).unwrap() {
            Found::Downloaded(m) => assert_eq!(m.version, 7),
            x => panic!("{x:?}"),
        }
        let (m, _) = read_set(&dir()).expect("installed where the next start looks");
        assert_eq!(m.version, 7);
        assert!(!next_dir().exists(), "the download folder is gone");
        // a broken set on the site isn't installed over the good one
        std::fs::write(site.join("top.json"), b"not json").unwrap();
        let mut m2: Manifest =
            serde_json::from_str(&std::fs::read_to_string(site.join("manifest.json")).unwrap()).unwrap();
        m2.version = 8;
        for f in m2.files.iter_mut() {
            if f.name == "top.json" {
                f.size = 8;
                f.sha256 = sha256_hex(b"not json");
            }
        }
        std::fs::write(site.join("manifest.json"), serde_json::to_string(&m2).unwrap()).unwrap();
        assert!(check(&url, 7).is_err());
        assert_eq!(read_set(&dir()).unwrap().0.version, 7, "still the good one");
        remove();
        let _ = std::fs::remove_dir_all(&site);
    }
}
