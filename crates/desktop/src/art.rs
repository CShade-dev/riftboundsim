//! Official card art. Images are fetched from Riot's card CDN (URLs from the bundled
//! snapshot), cached in `<data dir>/riftbound-sim/art/`, and uploaded as textures.
//!
//! Drawing code asks [`get`] for a printing code every frame. A miss queues the image and
//! the caller draws the hand-made face instead, so the UI never waits on the network.
//! Worker threads read the cache or download, decode and shrink; [`pump`] uploads the
//! results on the UI thread. "Download all" fills the cache for offline play.

use egui::{ColorImage, TextureHandle, TextureId, TextureOptions, Vec2};
use rb_engine::catalog::catalog;
use rb_engine::Cid;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

const WORKERS: usize = 4;
/// Textures are shrunk to this many pixels on the long side (the scans are 744x1039).
const MAX_SIDE: u32 = 640;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Job {
    Show,
    Fetch,
}

struct Queue {
    jobs: VecDeque<(String, Job)>,
    queued: HashSet<String>,
}

pub struct Progress {
    pub total: usize,
    pub done: usize,
    pub failed: usize,
    pub running: bool,
}

struct Store {
    tex: HashMap<String, (TextureHandle, Vec2)>,
    failed: HashSet<String>,
    asked: HashSet<String>,
    /// printing to show for a scripted card (set from the decks in play)
    cid_code: HashMap<Cid, String>,
    rx: Option<mpsc::Receiver<(String, Result<ColorImage, String>)>>,
}

struct Shared {
    q: Mutex<Queue>,
    cv: Condvar,
    tx: Mutex<mpsc::Sender<(String, Result<ColorImage, String>)>>,
    bulk_total: AtomicUsize,
    bulk_done: AtomicUsize,
    bulk_failed: AtomicUsize,
    bulk_running: AtomicBool,
    enabled: AtomicBool,
    dir: PathBuf,
}

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

fn store() -> &'static Mutex<Store> {
    STORE.get_or_init(|| {
        Mutex::new(Store {
            tex: HashMap::new(),
            failed: HashSet::new(),
            asked: HashSet::new(),
            cid_code: HashMap::new(),
            rx: None,
        })
    })
}

pub fn cache_dir() -> PathBuf {
    if let Ok(p) = std::env::var("RB_ART_DIR") {
        return PathBuf::from(p);
    }
    crate::platform::cache_dir().unwrap_or_else(crate::library::data_dir).join("art")
}

/// Cache file for a printing code: `OGN-302*` -> `OGN-302s.img`.
pub fn cache_file(dir: &std::path::Path, code: &str) -> PathBuf {
    let safe: String = code
        .chars()
        .map(|c| {
            if c == '*' {
                's'
            } else if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    dir.join(format!("{safe}.img"))
}

fn shared() -> &'static Arc<Shared> {
    SHARED.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        store().lock().unwrap().rx = Some(rx);
        let sh = Arc::new(Shared {
            q: Mutex::new(Queue { jobs: VecDeque::new(), queued: HashSet::new() }),
            cv: Condvar::new(),
            tx: Mutex::new(tx),
            bulk_total: AtomicUsize::new(0),
            bulk_done: AtomicUsize::new(0),
            bulk_failed: AtomicUsize::new(0),
            bulk_running: AtomicBool::new(false),
            enabled: AtomicBool::new(std::env::var("RB_NO_ART").is_err()),
            dir: cache_dir(),
        });
        for _ in 0..WORKERS {
            let s = sh.clone();
            std::thread::spawn(move || worker(s));
        }
        sh
    })
}

pub fn enabled() -> bool {
    shared().enabled.load(Relaxed)
}
pub fn set_enabled(v: bool) {
    shared().enabled.store(v, Relaxed)
}

// ------------------------------------------------------------------ worker side
fn url_for(code: &str) -> Option<String> {
    let cat = catalog();
    let i = cat.by_code(code)?;
    cat.get(i).image_for(code).map(|s| s.to_string())
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(25))).build().into();
    let get = |u: &str| -> Result<Vec<u8>, String> {
        let resp = agent.get(u).call().map_err(|e| e.to_string())?;
        let mut body = resp.into_body();
        body.with_config().limit(40 << 20).read_to_vec().map_err(|e| e.to_string())
    };
    // ask the image CDN for a smaller JPEG; fall back to the original PNG
    let small = format!("{url}?w={MAX_SIDE}&fm=jpg&q=85");
    match get(&small) {
        Ok(b) if image::guess_format(&b).is_ok() => Ok(b),
        _ => get(url),
    }
}

/// Bytes for a printing: from the cache, or downloaded and cached.
fn bytes_for(sh: &Shared, code: &str) -> Result<Vec<u8>, String> {
    let file = cache_file(&sh.dir, code);
    if let Ok(b) = std::fs::read(&file) {
        return Ok(b);
    }
    let url = url_for(code).ok_or_else(|| format!("no image for {code}"))?;
    let b = download(&url)?;
    image::guess_format(&b).map_err(|e| format!("{code}: not an image ({e})"))?;
    let _ = std::fs::create_dir_all(&sh.dir);
    let tmp = file.with_extension("part");
    if std::fs::write(&tmp, &b).is_ok() {
        let _ = std::fs::rename(&tmp, &file);
    }
    Ok(b)
}

pub fn decode(b: &[u8]) -> Result<ColorImage, String> {
    let img = image::load_from_memory(b).map_err(|e| e.to_string())?;
    let img = if img.width().max(img.height()) > MAX_SIDE {
        img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

fn worker(sh: Arc<Shared>) {
    loop {
        let (code, job) = {
            let mut q = sh.q.lock().unwrap();
            loop {
                if let Some(j) = q.jobs.pop_front() {
                    q.queued.remove(&j.0);
                    break j;
                }
                q = sh.cv.wait(q).unwrap();
            }
        };
        let r = bytes_for(&sh, &code);
        match job {
            Job::Show => {
                let out = r.and_then(|b| decode(&b));
                let _ = sh.tx.lock().unwrap().send((code, out));
            }
            Job::Fetch => {
                if r.is_err() {
                    sh.bulk_failed.fetch_add(1, Relaxed);
                }
                let done = sh.bulk_done.fetch_add(1, Relaxed) + 1;
                if done >= sh.bulk_total.load(Relaxed) {
                    sh.bulk_running.store(false, Relaxed);
                }
            }
        }
    }
}

fn enqueue(code: &str, job: Job) {
    let sh = shared();
    let mut q = sh.q.lock().unwrap();
    if job == Job::Show {
        // visible cards jump the queue (and replace a pending bulk fetch of the same image)
        if let Some(pos) = q.jobs.iter().position(|j| j.0 == code) {
            if q.jobs[pos].1 == Job::Show {
                return;
            }
            q.jobs.remove(pos);
            sh.bulk_done.fetch_add(1, Relaxed);
        }
        q.jobs.push_front((code.to_string(), job));
    } else {
        if q.queued.contains(code) {
            return;
        }
        q.jobs.push_back((code.to_string(), job));
    }
    q.queued.insert(code.to_string());
    sh.cv.notify_one();
}

// ------------------------------------------------------------------ UI side
/// Upload finished images. Call once per frame.
pub fn pump(ctx: &egui::Context) {
    let _ = shared();
    let mut st = store().lock().unwrap();
    let mut got = vec![];
    if let Some(rx) = &st.rx {
        for _ in 0..6 {
            match rx.try_recv() {
                Ok(x) => got.push(x),
                Err(_) => break,
            }
        }
    }
    for (code, r) in got {
        match r {
            Ok(img) => {
                let size = Vec2::new(img.size[0] as f32, img.size[1] as f32);
                let h = ctx.load_texture(format!("art-{code}"), img, TextureOptions::LINEAR);
                st.tex.insert(code, (h, size));
            }
            Err(_) => {
                st.failed.insert(code);
            }
        }
    }
}

/// Texture for a printing, if it's loaded. Asks for it otherwise.
pub fn get(code: &str) -> Option<(TextureId, Vec2)> {
    if !enabled() {
        return None;
    }
    let mut st = store().lock().unwrap();
    if let Some((h, s)) = st.tex.get(code) {
        return Some((h.id(), *s));
    }
    if st.failed.contains(code) || st.asked.contains(code) {
        return None;
    }
    st.asked.insert(code.to_string());
    drop(st);
    enqueue(code, Job::Show);
    None
}

/// Printing code to draw for a scripted card.
pub fn code_for(id: Cid) -> Option<String> {
    if let Some(c) = store().lock().unwrap().cid_code.get(&id) {
        return Some(c.clone());
    }
    let cat = catalog();
    cat.index_of_cid(id).map(|i| cat.get(i).key.clone())
}
pub fn get_cid(id: Cid) -> Option<(TextureId, Vec2)> {
    code_for(id).and_then(|c| get(&c))
}

/// Use these printings for the cards in play (your alt arts show as alt arts).
pub fn set_printings(codes: impl IntoIterator<Item = (Cid, String)>) {
    let mut st = store().lock().unwrap();
    st.cid_code.clear();
    for (id, c) in codes {
        st.cid_code.entry(id).or_insert(c);
    }
}

/// Queue every printing that isn't cached yet.
pub fn download_all() {
    let sh = shared();
    if sh.bulk_running.load(Relaxed) {
        return;
    }
    let dir = sh.dir.clone();
    let missing: Vec<String> = catalog()
        .cards
        .iter()
        .flat_map(|c| c.printings.iter().zip(c.images.iter()))
        .filter(|(p, u)| !u.is_empty() && !cache_file(&dir, p).exists())
        .map(|(p, _)| p.clone())
        .collect();
    sh.bulk_done.store(0, Relaxed);
    sh.bulk_failed.store(0, Relaxed);
    sh.bulk_total.store(missing.len(), Relaxed);
    if missing.is_empty() {
        return;
    }
    sh.bulk_running.store(true, Relaxed);
    for c in missing {
        enqueue(&c, Job::Fetch);
    }
}

pub fn progress() -> Progress {
    let sh = shared();
    Progress {
        total: sh.bulk_total.load(Relaxed),
        done: sh.bulk_done.load(Relaxed),
        failed: sh.bulk_failed.load(Relaxed),
        running: sh.bulk_running.load(Relaxed),
    }
}

/// How many printings are cached on disk, out of how many have images.
pub fn cached_count() -> (usize, usize) {
    static LAST: Mutex<Option<(std::time::Instant, (usize, usize))>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some((t, v)) = *last {
        if t.elapsed() < Duration::from_millis(1500) {
            return v;
        }
    }
    let v = count_cached();
    *last = Some((std::time::Instant::now(), v));
    v
}
fn count_cached() -> (usize, usize) {
    let dir = &shared().dir;
    let all: Vec<&String> = catalog()
        .cards
        .iter()
        .flat_map(|c| c.printings.iter().zip(c.images.iter()))
        .filter(|(_, u)| !u.is_empty())
        .map(|(p, _)| p)
        .collect();
    (all.iter().filter(|p| cache_file(dir, p).exists()).count(), all.len())
}

/// Forget failures so they're tried again (after "Download all", or going back online).
pub fn retry_failed() {
    let mut st = store().lock().unwrap();
    let st = &mut *st;
    st.failed.clear();
    let tex = &st.tex;
    st.asked.retain(|c| tex.contains_key(c));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_names_and_decode() {
        let d = PathBuf::from("/x");
        assert_eq!(cache_file(&d, "OGN-302*"), PathBuf::from("/x/OGN-302s.img"));
        assert_eq!(cache_file(&d, "VEN-SP1a"), PathBuf::from("/x/VEN-SP1a.img"));
        // a big PNG is decoded and shrunk to MAX_SIDE
        let img = image::RgbaImage::from_pixel(744, 1039, image::Rgba([200, 40, 40, 255]));
        let mut png = vec![];
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let c = decode(&png).unwrap();
        assert_eq!(c.size[1], MAX_SIDE as usize);
        assert!(c.size[0] < c.size[1]);
        assert!(url_for("OGN-030").unwrap().starts_with("https://"));
        assert!(url_for("OGN-030a").is_some());
    }
}
