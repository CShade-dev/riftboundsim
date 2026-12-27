//! Sound effects. The app ships real card-table foley (cards sliding and landing, chips, impacts)
//! from Kenney's CC0 packs, built by `tools/build_sounds.sh`; most sounds have several takes that
//! play in turn. A file in the `sounds` folder of the app's data folder with a sound's name
//! (`conquer.wav`, `play_unit.ogg`, …: wav, ogg, mp3 or flac) replaces that sound. If a shipped
//! sound can't be decoded, a made-in-code version (short synthesized tones and noise) plays instead.
//!
//! Playback runs on its own thread that owns the audio device; the UI sends it what to play. With no
//! audio device, or in tests, nothing plays and nothing fails. Volume and mute are saved in
//! `sound.json` next to the decks.

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Instant;

const RATE: u32 = 44_100;

/// Everything that makes a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sfx {
    Click,
    Draw,
    PlayUnit,
    PlaySpell,
    PlayGear,
    Hide,
    Move,
    Hit,
    Die,
    Combat,
    Score,
    Conquer,
    YourTurn,
    TheirTurn,
    Win,
    Lose,
    Error,
    Rune,
    PackTear,
    CardFlip,
    RevealRare,
    RevealEpic,
    RevealFoil,
    Shuffle,
}

impl Sfx {
    pub const ALL: [Sfx; 24] = [
        Sfx::Click,
        Sfx::Draw,
        Sfx::PlayUnit,
        Sfx::PlaySpell,
        Sfx::PlayGear,
        Sfx::Hide,
        Sfx::Move,
        Sfx::Hit,
        Sfx::Die,
        Sfx::Combat,
        Sfx::Score,
        Sfx::Conquer,
        Sfx::YourTurn,
        Sfx::TheirTurn,
        Sfx::Win,
        Sfx::Lose,
        Sfx::Error,
        Sfx::Rune,
        Sfx::PackTear,
        Sfx::CardFlip,
        Sfx::RevealRare,
        Sfx::RevealEpic,
        Sfx::RevealFoil,
        Sfx::Shuffle,
    ];
    /// The file name (without extension) that replaces this sound.
    pub fn file(self) -> &'static str {
        match self {
            Sfx::Click => "click",
            Sfx::Draw => "draw",
            Sfx::PlayUnit => "play_unit",
            Sfx::PlaySpell => "play_spell",
            Sfx::PlayGear => "play_gear",
            Sfx::Hide => "hide",
            Sfx::Move => "move",
            Sfx::Hit => "hit",
            Sfx::Die => "die",
            Sfx::Combat => "combat",
            Sfx::Score => "score",
            Sfx::Conquer => "conquer",
            Sfx::YourTurn => "your_turn",
            Sfx::TheirTurn => "their_turn",
            Sfx::Win => "win",
            Sfx::Lose => "lose",
            Sfx::Error => "error",
            Sfx::Rune => "rune",
            Sfx::PackTear => "pack_tear",
            Sfx::CardFlip => "card_flip",
            Sfx::RevealRare => "reveal_rare",
            Sfx::RevealEpic => "reveal_epic",
            Sfx::RevealFoil => "reveal_foil",
            Sfx::Shuffle => "shuffle",
        }
    }
    /// How loud this one is next to the others.
    fn gain(self) -> f32 {
        match self {
            Sfx::Click => 0.3,
            Sfx::Error => 0.35,
            Sfx::YourTurn | Sfx::TheirTurn => 0.45,
            Sfx::Hit => 0.5,
            Sfx::Die => 0.55,
            Sfx::Rune | Sfx::RevealFoil | Sfx::Shuffle => 0.55,
            Sfx::Win | Sfx::Lose | Sfx::RevealEpic | Sfx::RevealRare => 0.6,
            Sfx::Draw | Sfx::Move | Sfx::CardFlip | Sfx::Score | Sfx::Combat => 0.75,
            _ => 0.7,
        }
    }
    /// The shortest gap between two of the same (a burst of damage is one hit, not ten).
    fn gap(self) -> f32 {
        match self {
            Sfx::Hit | Sfx::Draw | Sfx::Rune | Sfx::Move => 0.09,
            Sfx::Click | Sfx::CardFlip => 0.04,
            _ => 0.15,
        }
    }
}

// ------------------------------------------------------------------ synthesis

/// A small deterministic noise source.
struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Tri,
    Square,
    Saw,
}
fn wave(w: Wave, ph: f32) -> f32 {
    let x = ph.fract();
    match w {
        Wave::Sine => (x * std::f32::consts::TAU).sin(),
        Wave::Tri => 1.0 - 4.0 * (x - 0.5).abs(),
        Wave::Square => {
            if x < 0.5 {
                0.6
            } else {
                -0.6
            }
        }
        Wave::Saw => (2.0 * x - 1.0) * 0.7,
    }
}

/// A buffer being written: sounds are laid on top of each other at offsets.
struct Mix(Vec<f32>);
impl Mix {
    fn new(secs: f32) -> Mix {
        Mix(vec![0.0; (secs * RATE as f32) as usize])
    }
    fn n(secs: f32) -> usize {
        (secs * RATE as f32) as usize
    }
    /// A tone gliding from `f0` to `f1` Hz, with a quick attack and an exponential fade (`decay`: seconds to fall to ~5%).
    fn tone(&mut self, at: f32, dur: f32, f0: f32, f1: f32, w: Wave, vol: f32, attack: f32, decay: f32, vibrato: f32) {
        let (s0, n) = (Mix::n(at), Mix::n(dur));
        let mut ph = 0.0f32;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let k = t / dur;
            let f = f0 * (f1 / f0).powf(k) * (1.0 + vibrato * (t * 6.0 * std::f32::consts::TAU).sin());
            ph += f / RATE as f32;
            let env = (t / attack.max(1e-4)).min(1.0) * (-3.0 * t / decay.max(1e-3)).exp() * (1.0 - k).powf(0.3);
            if let Some(s) = self.0.get_mut(s0 + i) {
                *s += wave(w, ph) * env * vol;
            }
        }
    }
    /// Noise, low-passed by `smooth` (0: none, close to 1: dull), with the same envelope shape.
    fn noise(&mut self, at: f32, dur: f32, vol: f32, attack: f32, decay: f32, smooth0: f32, smooth1: f32, seed: u32) {
        let (s0, n) = (Mix::n(at), Mix::n(dur));
        let mut r = Noise(seed.max(1));
        let mut lp = 0.0f32;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let k = t / dur;
            let a = smooth0 + (smooth1 - smooth0) * k;
            lp = lp * a + r.next() * (1.0 - a);
            let env = (t / attack.max(1e-4)).min(1.0) * (-3.0 * t / decay.max(1e-3)).exp() * (1.0 - k).powf(0.3);
            if let Some(s) = self.0.get_mut(s0 + i) {
                *s += lp * env * vol * (1.0 + 2.0 * a);
            }
        }
    }
    /// A bell: a few inharmonic partials.
    fn bell(&mut self, at: f32, f: f32, vol: f32, decay: f32) {
        for (m, v) in [(1.0, 1.0), (2.01, 0.45), (2.76, 0.25), (5.4, 0.12)] {
            self.tone(at, decay * 1.4, f * m, f * m, Wave::Sine, vol * v, 0.002, decay / m.sqrt(), 0.0);
        }
    }
    /// Scaled so the loudest sample is `peak`, with short fades at both ends against clicks.
    fn done(mut self, peak: f32) -> Vec<f32> {
        // fade the very ends first (no clicks), then scale so the loudest sample is `peak`
        let f = Mix::n(0.002).min(self.0.len() / 2);
        let len = self.0.len();
        for i in 0..f {
            let g = i as f32 / f as f32;
            self.0[i] *= g;
            self.0[len - 1 - i] *= g;
        }
        let m = self.0.iter().fold(0.0f32, |a, s| a.max(s.abs()));
        if m > 0.0 {
            for s in self.0.iter_mut() {
                *s *= peak / m;
            }
        }
        self.0
    }
}

/// The made-in-code version of a sound (mono, 44.1 kHz).
pub fn synth(s: Sfx) -> Vec<f32> {
    use Wave::*;
    let mut m;
    match s {
        Sfx::Click => {
            m = Mix::new(0.05);
            m.tone(0.0, 0.05, 2400.0, 1800.0, Sine, 1.0, 0.001, 0.012, 0.0);
            m.noise(0.0, 0.02, 0.3, 0.001, 0.006, 0.2, 0.2, 7);
        }
        Sfx::Draw => {
            m = Mix::new(0.16);
            m.noise(0.0, 0.16, 1.0, 0.03, 0.09, 0.85, 0.4, 11);
        }
        Sfx::PlayUnit => {
            m = Mix::new(0.38);
            m.tone(0.0, 0.3, 120.0, 52.0, Sine, 1.0, 0.003, 0.12, 0.0);
            m.noise(0.0, 0.08, 0.6, 0.001, 0.03, 0.6, 0.9, 3);
            m.tone(0.02, 0.32, 392.0, 392.0, Tri, 0.18, 0.01, 0.15, 0.0);
        }
        Sfx::PlaySpell => {
            m = Mix::new(0.55);
            for (k, f) in [660.0, 880.0, 1320.0, 1760.0].iter().enumerate() {
                m.tone(k as f32 * 0.05, 0.4, *f, *f * 1.02, Sine, 0.5, 0.01, 0.22, 0.004);
            }
            m.noise(0.0, 0.5, 0.12, 0.08, 0.3, 0.1, 0.05, 5);
        }
        Sfx::PlayGear => {
            m = Mix::new(0.4);
            for (f, v) in [(523.0, 1.0), (1187.0, 0.6), (1840.0, 0.45), (2650.0, 0.3)] {
                m.tone(0.0, 0.4, f, f, Sine, v, 0.001, 0.16, 0.0);
            }
            m.noise(0.0, 0.03, 0.5, 0.001, 0.01, 0.1, 0.1, 9);
        }
        Sfx::Hide => {
            m = Mix::new(0.3);
            m.noise(0.0, 0.3, 1.0, 0.04, 0.18, 0.3, 0.92, 13);
            m.tone(0.0, 0.25, 500.0, 250.0, Sine, 0.15, 0.02, 0.12, 0.0);
        }
        Sfx::Move => {
            m = Mix::new(0.2);
            m.noise(0.0, 0.2, 1.0, 0.05, 0.1, 0.9, 0.6, 17);
        }
        Sfx::Hit => {
            m = Mix::new(0.18);
            m.noise(0.0, 0.1, 1.0, 0.001, 0.03, 0.5, 0.8, 19);
            m.tone(0.0, 0.16, 180.0, 70.0, Sine, 0.9, 0.001, 0.07, 0.0);
        }
        Sfx::Die => {
            m = Mix::new(0.55);
            m.tone(0.0, 0.5, 420.0, 110.0, Tri, 0.8, 0.005, 0.3, 0.01);
            m.noise(0.0, 0.45, 0.35, 0.01, 0.25, 0.7, 0.95, 23);
        }
        Sfx::Combat => {
            m = Mix::new(0.8);
            m.tone(0.0, 0.75, 196.0, 200.0, Saw, 0.6, 0.08, 0.5, 0.003);
            m.tone(0.0, 0.75, 294.0, 300.0, Saw, 0.45, 0.1, 0.5, 0.003);
            m.noise(0.0, 0.12, 0.5, 0.001, 0.05, 0.5, 0.8, 29);
        }
        Sfx::Score => {
            m = Mix::new(0.8);
            m.bell(0.0, 880.0, 0.8, 0.45);
            m.bell(0.07, 1320.0, 0.5, 0.4);
        }
        Sfx::Conquer => {
            m = Mix::new(1.0);
            for (k, f) in [523.0, 659.0, 784.0, 1046.0].iter().enumerate() {
                m.tone(k as f32 * 0.09, 0.6, *f, *f, Tri, 0.6, 0.005, 0.35, 0.003);
            }
            m.bell(0.27, 1046.0, 0.5, 0.5);
        }
        Sfx::YourTurn => {
            m = Mix::new(0.7);
            m.bell(0.0, 659.0, 0.7, 0.35);
            m.bell(0.14, 988.0, 0.7, 0.45);
        }
        Sfx::TheirTurn => {
            m = Mix::new(0.5);
            m.bell(0.0, 392.0, 0.6, 0.3);
        }
        Sfx::Win => {
            m = Mix::new(1.8);
            for (k, f) in [523.0, 659.0, 784.0].iter().enumerate() {
                m.tone(k as f32 * 0.12, 0.35, *f, *f, Tri, 0.6, 0.005, 0.2, 0.0);
            }
            for f in [523.0, 659.0, 784.0, 1046.0] {
                m.tone(0.36, 1.4, f, f, Saw, 0.22, 0.04, 0.9, 0.004);
            }
            m.bell(0.36, 1046.0, 0.5, 0.8);
        }
        Sfx::Lose => {
            m = Mix::new(1.6);
            for (k, f) in [392.0, 311.0, 262.0].iter().enumerate() {
                m.tone(k as f32 * 0.22, 0.6, *f, *f * 0.98, Tri, 0.6, 0.01, 0.35, 0.006);
            }
            m.tone(0.66, 0.9, 196.0, 185.0, Saw, 0.25, 0.05, 0.6, 0.0);
        }
        Sfx::Error => {
            m = Mix::new(0.24);
            m.tone(0.0, 0.09, 180.0, 170.0, Square, 0.7, 0.002, 0.08, 0.0);
            m.tone(0.12, 0.1, 150.0, 140.0, Square, 0.7, 0.002, 0.08, 0.0);
        }
        Sfx::Rune => {
            m = Mix::new(0.3);
            m.bell(0.0, 1568.0, 0.6, 0.15);
        }
        // pack opening: foil ripping (a crackle of short bursts, then a whoosh), a card sliding off
        // the stack, and the reveals: a chime for a Rare, a swell for an Epic, sparkles for the foil
        Sfx::PackTear => {
            m = Mix::new(0.62);
            for k in 0..18u32 {
                let at = k as f32 * 0.017 + (k * 7 % 5) as f32 * 0.002;
                m.noise(at, 0.045, 0.5 + 0.5 * ((k * 3 % 4) as f32 / 3.0), 0.001, 0.012, 0.05, 0.35, 31 + k);
            }
            m.tone(0.0, 0.14, 900.0, 2600.0, Saw, 0.07, 0.005, 0.07, 0.0);
            m.noise(0.30, 0.3, 0.45, 0.02, 0.15, 0.55, 0.9, 37);
        }
        Sfx::CardFlip => {
            m = Mix::new(0.16);
            m.noise(0.0, 0.14, 1.0, 0.012, 0.06, 0.75, 0.35, 41);
            m.tone(0.1, 0.05, 1800.0, 1500.0, Sine, 0.15, 0.001, 0.015, 0.0);
        }
        Sfx::RevealRare => {
            m = Mix::new(1.0);
            m.bell(0.0, 1046.0, 0.7, 0.5);
            m.bell(0.08, 1568.0, 0.6, 0.55);
            m.bell(0.16, 2093.0, 0.4, 0.55);
            m.noise(0.0, 0.6, 0.1, 0.05, 0.35, 0.2, 0.1, 43);
        }
        Sfx::RevealEpic => {
            m = Mix::new(1.7);
            m.tone(0.0, 0.9, 82.0, 60.0, Sine, 0.9, 0.005, 0.4, 0.0);
            for (k, f) in [523.0, 659.0, 784.0, 1046.0, 1318.0].iter().enumerate() {
                m.tone(k as f32 * 0.055, 0.5, *f, *f, Tri, 0.45, 0.004, 0.3, 0.003);
            }
            for f in [523.0, 784.0, 1046.0, 1318.0] {
                m.tone(0.28, 1.35, f, f * 1.003, Saw, 0.16, 0.12, 0.8, 0.004);
            }
            m.bell(0.3, 2093.0, 0.5, 0.9);
            m.noise(0.25, 1.2, 0.12, 0.2, 0.6, 0.1, 0.05, 47);
        }
        Sfx::Shuffle => {
            m = Mix::new(0.9);
            for k in 0..8u32 {
                m.noise(k as f32 * 0.09, 0.12, 0.8, 0.01, 0.05, 0.8, 0.5, 59 + k);
            }
        }
        Sfx::RevealFoil => {
            m = Mix::new(1.1);
            for (k, f) in [2637.0, 3136.0, 3520.0, 2349.0, 3951.0, 2794.0, 3322.0].iter().enumerate() {
                m.bell(k as f32 * 0.07, *f, 0.35, 0.3);
            }
            m.noise(0.0, 0.9, 0.08, 0.1, 0.5, 0.0, 0.0, 53);
        }
    }
    m.done(0.9)
}

// ------------------------------------------------------------------ settings

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    pub volume: f32,
    pub muted: bool,
    /// lighter board effects: no shaking, no big entrances, fewer particles (Rules › Effects)
    #[serde(default)]
    pub light_fx: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { volume: 0.6, muted: false, light_fx: false }
    }
}

fn settings_path() -> std::path::PathBuf {
    std::env::var("RB_SOUND_FILE").map(Into::into).unwrap_or_else(|_| crate::library::data_dir().join("sound.json"))
}
pub fn load_settings() -> Settings {
    std::fs::read_to_string(settings_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
pub fn save_settings(s: &Settings) {
    if let Ok(t) = serde_json::to_string(s) {
        let p = settings_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, t);
    }
}

/// The folder whose files replace the made-in-code sounds.
pub fn sounds_dir() -> std::path::PathBuf {
    std::env::var("RB_SOUNDS_DIR").map(Into::into).unwrap_or_else(|_| crate::library::data_dir().join("sounds"))
}

/// A sound ready to play: interleaved samples.
#[derive(Clone)]
pub struct Clip {
    pub channels: u16,
    pub rate: u32,
    pub data: std::sync::Arc<Vec<f32>>,
}

macro_rules! takes { ($($f:literal),*) => { &[$(include_bytes!(concat!("../assets/sounds/", $f, ".ogg")) as &[u8]),*] } }

/// The takes the app ships for a sound (see `assets/sounds/LICENSE.txt`).
fn shipped(s: Sfx) -> &'static [&'static [u8]] {
    match s {
        Sfx::Click => takes!("click_1"),
        Sfx::Draw => takes!("draw_1", "draw_2", "draw_3", "draw_4"),
        Sfx::PlayUnit => takes!("play_unit_1", "play_unit_2", "play_unit_3", "play_unit_4"),
        Sfx::PlaySpell => takes!("play_spell_1", "play_spell_2", "play_spell_3", "play_spell_4"),
        Sfx::PlayGear => takes!("play_gear_1", "play_gear_2"),
        Sfx::Hide => takes!("hide_1", "hide_2", "hide_3"),
        Sfx::Move => takes!("move_1", "move_2", "move_3", "move_4"),
        Sfx::Hit => takes!("hit_1", "hit_2", "hit_3", "hit_4", "hit_5"),
        Sfx::Die => takes!("die_1", "die_2", "die_3", "die_4"),
        Sfx::Combat => takes!("combat_1", "combat_2", "combat_3"),
        Sfx::Score => takes!("score_1", "score_2", "score_3", "score_4", "score_5", "score_6"),
        Sfx::Conquer => takes!("conquer_1"),
        Sfx::YourTurn => takes!("your_turn_1"),
        Sfx::TheirTurn => takes!("their_turn_1"),
        Sfx::Win => takes!("win_1"),
        Sfx::Lose => takes!("lose_1"),
        Sfx::Error => takes!("error_1"),
        Sfx::Rune => takes!("rune_1", "rune_2", "rune_3"),
        Sfx::PackTear => takes!("pack_tear_1", "pack_tear_2"),
        Sfx::CardFlip => takes!("card_flip_1"),
        Sfx::RevealRare => takes!("reveal_rare_1"),
        Sfx::RevealEpic => takes!("reveal_epic_1"),
        Sfx::RevealFoil => takes!("reveal_foil_1"),
        Sfx::Shuffle => takes!("shuffle_1"),
    }
}

/// Decodes a whole sound (at most 10 seconds of it).
fn decode<R: std::io::Read + std::io::Seek + Send + Sync + 'static>(r: R) -> Option<Clip> {
    use rodio::Source;
    let dec = rodio::Decoder::new(r).ok()?;
    let (channels, rate) = (dec.channels().get(), dec.sample_rate().get());
    let data: Vec<f32> = dec.take(rate as usize * channels as usize * 10).collect();
    if data.is_empty() {
        return None;
    }
    Some(Clip { channels, rate, data: std::sync::Arc::new(data) })
}

/// Your file for this sound, decoded (None: no file, or one that won't decode).
pub fn load_file(dir: &std::path::Path, s: Sfx) -> Option<Clip> {
    ["wav", "ogg", "mp3", "flac"].iter().find_map(|ext| {
        let f = std::fs::File::open(dir.join(format!("{}.{ext}", s.file()))).ok()?;
        decode(std::io::BufReader::new(f))
    })
}

/// The shipped takes of a sound, decoded.
pub fn shipped_clips(s: Sfx) -> Vec<Clip> {
    shipped(s).iter().filter_map(|b| decode(std::io::Cursor::new(*b))).collect()
}

/// Every sound's takes: your file where there is one, the shipped takes otherwise, and the
/// made-in-code version if those won't decode. Also says which came from your files.
pub fn clips(dir: &std::path::Path) -> (HashMap<Sfx, Vec<Clip>>, Vec<Sfx>) {
    let mut m = HashMap::new();
    let mut from_files = vec![];
    for s in Sfx::ALL {
        let takes = match load_file(dir, s) {
            Some(c) => {
                from_files.push(s);
                vec![c]
            }
            None => {
                let v = shipped_clips(s);
                if v.is_empty() {
                    vec![Clip { channels: 1, rate: RATE, data: std::sync::Arc::new(synth(s)) }]
                } else {
                    v
                }
            }
        };
        m.insert(s, takes);
    }
    (m, from_files)
}

/// Which take plays next: never the one that just played, when there's a choice.
fn next_take(last: Option<usize>, n: usize, roll: u32) -> usize {
    match (last, n) {
        (_, 0 | 1) => 0,
        (None, n) => roll as usize % n,
        (Some(l), n) => (l + 1 + roll as usize % (n - 1)) % n,
    }
}

// ------------------------------------------------------------------ the player

/// The UI's handle: `play` is cheap and never blocks.
pub struct Sound {
    tx: Option<mpsc::Sender<(Sfx, f32)>>,
    pub settings: Settings,
    last: HashMap<Sfx, Instant>,
    /// what was asked to play (tests read it; the last 64)
    pub played: Vec<Sfx>,
    /// when the phone last buzzed (haptics are spaced out like sounds)
    buzzed: Option<Instant>,
}

impl Sound {
    /// Starts the audio thread (not in tests, nor with RB_NO_SOUND set).
    pub fn new() -> Sound {
        let settings = if cfg!(test) { Settings::default() } else { load_settings() };
        let tx = if cfg!(test) || std::env::var_os("RB_NO_SOUND").is_some() {
            None
        } else {
            let (tx, rx) = mpsc::channel::<(Sfx, f32)>();
            let dir = sounds_dir();
            let _ = std::thread::Builder::new().name("sound".into()).spawn(move || {
                crate::platform::ambient_audio();
                let Ok(mut sink) = rodio::DeviceSinkBuilder::open_default_sink() else { return };
                sink.log_on_drop(false);
                let (clips, _) = clips(&dir);
                use rodio::Source;
                let mut last: HashMap<Sfx, usize> = HashMap::new();
                let mut roll = Noise(0x9E37_79B9);
                while let Ok((s, v)) = rx.recv() {
                    let Some(takes) = clips.get(&s) else { continue };
                    let k = next_take(last.get(&s).copied(), takes.len(), (roll.next().abs() * 1e6) as u32);
                    last.insert(s, k);
                    let c = &takes[k];
                    let (Some(ch), Some(r)) = (std::num::NonZero::new(c.channels), std::num::NonZero::new(c.rate))
                    else {
                        continue;
                    };
                    let buf = rodio::buffer::SamplesBuffer::new(ch, r, c.data.as_slice().to_vec());
                    sink.mixer().add(buf.amplify(v));
                }
            });
            Some(tx)
        };
        Sound { tx, settings, last: HashMap::new(), played: vec![], buzzed: None }
    }
    pub fn play(&mut self, s: Sfx) {
        // iPhone: the game's moments are felt as well as heard (and still felt with the sound off;
        // the phone's own haptics setting turns them off)
        use crate::platform::Haptic;
        let hap = match s {
            Sfx::Click => Some(Haptic::Tap),
            Sfx::PlayUnit | Sfx::PlaySpell | Sfx::PlayGear | Sfx::Hide | Sfx::Score => Some(Haptic::Play),
            Sfx::Combat | Sfx::Conquer | Sfx::Die | Sfx::PackTear => Some(Haptic::Hit),
            Sfx::YourTurn | Sfx::RevealRare => Some(Haptic::Select),
            Sfx::Win | Sfx::RevealEpic | Sfx::RevealFoil => Some(Haptic::Win),
            Sfx::Lose | Sfx::Error => Some(Haptic::Lose),
            _ => None,
        };
        if let Some(h) = hap {
            let now = Instant::now();
            if matches!(h, Haptic::Win | Haptic::Lose)
                || self.buzzed.is_none_or(|t| now.duration_since(t).as_secs_f32() > 0.07)
            {
                self.buzzed = Some(now);
                crate::platform::haptic(h);
            }
        }
        if self.settings.muted || self.settings.volume <= 0.0 {
            return;
        }
        let now = Instant::now();
        if self.last.get(&s).is_some_and(|t| now.duration_since(*t).as_secs_f32() < s.gap()) {
            return;
        }
        self.last.insert(s, now);
        self.played.push(s);
        if self.played.len() > 64 {
            self.played.remove(0);
        }
        let v = self.settings.volume.clamp(0.0, 1.0);
        if let Some(tx) = &self.tx {
            let _ = tx.send((s, v * v * s.gain()));
        }
    }
    pub fn set(&mut self, s: Settings) {
        self.settings = s;
        if !cfg!(test) {
            save_settings(&s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_sound_is_made_and_fits() {
        for s in Sfx::ALL {
            let v = synth(s);
            let secs = v.len() as f32 / RATE as f32;
            assert!(secs > 0.03 && secs <= 2.0, "{s:?}: {secs} s");
            let peak = v.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!(peak > 0.5 && peak <= 0.91, "{s:?}: peak {peak}");
            assert!(v.iter().all(|x| x.is_finite()));
            assert!(v.first().unwrap().abs() < 0.05 && v.last().unwrap().abs() < 0.05, "{s:?} starts and ends quietly");
        }
        // the same every time
        assert_eq!(synth(Sfx::Conquer), synth(Sfx::Conquer));
        let names: std::collections::HashSet<_> = Sfx::ALL.iter().map(|s| s.file()).collect();
        assert_eq!(names.len(), Sfx::ALL.len());
    }
    #[test]
    fn your_file_replaces_a_sound() {
        let dir = std::env::temp_dir().join(format!("rb-sounds-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // a 0.1 s 440 Hz 16-bit mono wav
        let n = 4410u32;
        let mut w: Vec<u8> = vec![];
        w.extend(b"RIFF");
        w.extend((36 + n * 2).to_le_bytes());
        w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes());
        w.extend(1u16.to_le_bytes());
        w.extend(1u16.to_le_bytes());
        w.extend(44100u32.to_le_bytes());
        w.extend(88200u32.to_le_bytes());
        w.extend(2u16.to_le_bytes());
        w.extend(16u16.to_le_bytes());
        w.extend(b"data");
        w.extend((n * 2).to_le_bytes());
        for i in 0..n {
            let s = ((i as f32 * 440.0 / 44100.0 * std::f32::consts::TAU).sin() * 12000.0) as i16;
            w.extend(s.to_le_bytes());
        }
        std::fs::write(dir.join("conquer.wav"), &w).unwrap();
        std::fs::write(dir.join("hit.ogg"), b"not a sound").unwrap();
        let (m, files) = clips(&dir);
        assert_eq!(files, vec![Sfx::Conquer], "only the good file counts");
        assert_eq!(m[&Sfx::Conquer].len(), 1, "your file is the only take");
        let c = &m[&Sfx::Conquer][0];
        assert_eq!((c.channels, c.rate), (1, 44100));
        assert!((c.data.len() as i64 - n as i64).abs() <= 1, "{}", c.data.len());
        assert_eq!(m[&Sfx::Hit].len(), shipped(Sfx::Hit).len(), "a broken file falls back to the shipped takes");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn every_shipped_take_decodes_and_fits() {
        for s in Sfx::ALL {
            let takes = shipped_clips(s);
            assert_eq!(takes.len(), shipped(s).len(), "{s:?}: every take decodes");
            for c in &takes {
                let secs = c.data.len() as f32 / (c.rate as f32 * c.channels as f32);
                assert!(secs > 0.05 && secs <= 2.0, "{s:?}: {secs} s");
                let peak = c.data.iter().fold(0.0f32, |a, x| a.max(x.abs()));
                assert!(peak > 0.3 && peak <= 1.05, "{s:?}: peak {peak}");
            }
        }
    }
    #[test]
    fn takes_take_turns() {
        assert_eq!(next_take(None, 1, 7), 0);
        assert_eq!(next_take(Some(0), 1, 7), 0);
        for roll in 0..50 {
            for l in 0..4 {
                assert_ne!(next_take(Some(l), 4, roll), l, "the same take never plays twice in a row");
            }
        }
        let seen: std::collections::HashSet<_> = (0..40).map(|r| next_take(Some(0), 4, r)).collect();
        assert_eq!(seen.len(), 3, "and the others all get a turn");
    }
    #[test]
    fn muting_and_repeats() {
        let mut s = Sound::new();
        s.play(Sfx::Hit);
        s.play(Sfx::Hit);
        s.play(Sfx::Score);
        assert_eq!(s.played, vec![Sfx::Hit, Sfx::Score], "a second hit right away is one hit");
        s.set(Settings { volume: 0.6, muted: true, light_fx: false });
        s.play(Sfx::Win);
        assert_eq!(s.played.len(), 2, "muted plays nothing");
        s.set(Settings { volume: 0.0, muted: false, light_fx: false });
        s.play(Sfx::Win);
        assert_eq!(s.played.len(), 2, "volume 0 plays nothing");
    }
}
