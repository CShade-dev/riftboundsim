//! What differs on iPhone, kept in one place: where files live, the clipboard, keeping the screen
//! on and how the app's sounds share the speaker. Desktop builds get the plain versions (egui's own clipboard, the usual data folder).
//!
//! iPhone: your decks, league runs, replays and settings go in the app's Documents folder, which the
//! Files app shows under On My iPhone › Riftbound (copy a desktop `decks.json` in there to bring your
//! decks over). Downloaded card art goes in Library/Caches, out of sight, where iOS may clear it when
//! space is short. The clipboard is UIPasteboard, since egui has none on iOS.

use std::path::PathBuf;

/// The folder for decks, runs, replays and settings (inside it: `riftbound-sim` on desktop).
pub fn data_base() -> Option<PathBuf> {
    #[cfg(target_os = "ios")]
    {
        return std::env::var("HOME").ok().map(|h| PathBuf::from(h).join("Documents"));
    }
    #[allow(unreachable_code)]
    None
}

/// Where downloaded card art is kept on iPhone (None: next to the rest of the data).
pub fn cache_dir() -> Option<PathBuf> {
    #[cfg(target_os = "ios")]
    {
        return std::env::var("HOME").ok().map(|h| PathBuf::from(h).join("Library").join("Caches"));
    }
    #[allow(unreachable_code)]
    None
}

/// True on a phone: touch first, phone layouts.
pub const PHONE: bool = cfg!(target_os = "ios");

/// Put text on the system clipboard where egui can't (iPhone). Returns false where egui does it.
pub fn copy(_text: &str) -> bool {
    #[cfg(target_os = "ios")]
    {
        use objc2_foundation::NSString;
        let pb = objc2_ui_kit::UIPasteboard::generalPasteboard();
        unsafe { pb.setString(Some(&NSString::from_str(_text))) };
        return true;
    }
    #[allow(unreachable_code)]
    false
}

/// What's on the clipboard, for the Paste buttons next to text boxes on iPhone (the keyboard there
/// has no paste of its own for egui's boxes). None where there's no system clipboard to read.
pub fn paste() -> Option<String> {
    #[cfg(target_os = "ios")]
    {
        let pb = objc2_ui_kit::UIPasteboard::generalPasteboard();
        return unsafe { pb.string() }.map(|s| s.to_string());
    }
    #[allow(unreachable_code)]
    std::env::var("RB_FAKE_CLIPBOARD").ok()
}

/// Keep the screen from locking (a theorycraft or speed run going). iPhone only, and only from
/// the main thread; on desktop `awake::KeepAwake` holds off sleep instead.
pub fn keep_screen_on(_on: bool) {
    #[cfg(target_os = "ios")]
    {
        use std::sync::atomic::{AtomicU8, Ordering};
        static LAST: AtomicU8 = AtomicU8::new(2);
        if LAST.swap(_on as u8, Ordering::Relaxed) == _on as u8 {
            return;
        }
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            objc2_ui_kit::UIApplication::sharedApplication(mtm).setIdleTimerDisabled(_on);
        }
    }
}

/// iPhone: play sounds as a game should, mixed in with whatever music is already playing and quiet
/// when the phone is on silent (the Ambient category). Without this, iOS's default would stop the
/// user's music the moment the app opened. Call before the audio device is opened.
pub fn ambient_audio() {
    #[cfg(target_os = "ios")]
    unsafe {
        use objc2_avf_audio::{AVAudioSession, AVAudioSessionCategoryAmbient};
        if let Some(cat) = AVAudioSessionCategoryAmbient {
            let _ = AVAudioSession::sharedInstance().setCategory_error(cat);
        }
    }
}

/// The taps you feel on iPhone (the Taptic Engine); nothing elsewhere.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Haptic {
    /// a button
    Tap,
    /// a choice in a set, a tab, a picked card
    Select,
    /// a card played, a unit moved
    Play,
    /// combat, a conquest, a unit dying
    Hit,
    /// a win
    Win,
    /// a loss, something refused
    Lose,
}
pub fn haptic(_h: Haptic) {
    #[cfg(target_os = "ios")]
    {
        use objc2_ui_kit::{
            UIImpactFeedbackGenerator, UIImpactFeedbackStyle, UINotificationFeedbackGenerator,
            UINotificationFeedbackType, UISelectionFeedbackGenerator,
        };
        let Some(mtm) = objc2::MainThreadMarker::new() else { return };
        #[allow(deprecated)]
        let impact =
            |s: UIImpactFeedbackStyle| UIImpactFeedbackGenerator::initWithStyle(mtm.alloc(), s).impactOccurred();
        match _h {
            Haptic::Tap => impact(UIImpactFeedbackStyle::Light),
            Haptic::Select => UISelectionFeedbackGenerator::new(mtm).selectionChanged(),
            Haptic::Play => impact(UIImpactFeedbackStyle::Medium),
            Haptic::Hit => impact(UIImpactFeedbackStyle::Heavy),
            Haptic::Win => {
                UINotificationFeedbackGenerator::new(mtm).notificationOccurred(UINotificationFeedbackType::Success)
            }
            Haptic::Lose => {
                UINotificationFeedbackGenerator::new(mtm).notificationOccurred(UINotificationFeedbackType::Warning)
            }
        }
    }
}
