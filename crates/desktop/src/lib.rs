//! Riftbound practice simulator: the app as a library, so the desktop binary (`main.rs`) and the
//! iPhone app (a static library the Xcode project links, entered at `riftbound_main`) share it.
pub mod app;
mod awake;
mod sound;
mod art;
mod draw;
mod library;
mod net;
mod prices;
mod webdecks;
mod topdecks;
mod replays;
mod link;
mod stats;
pub mod platform;
mod content;

use std::sync::Arc;

fn fonts() -> egui::FontDefinitions {
    use egui::{FontData, FontFamily};
    let mut f = egui::FontDefinitions::default();
    f.font_data.insert("inter".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Inter-Medium.otf"))));
    f.font_data.insert("inter-bold".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Inter-Bold.otf"))));
    f.font_data.insert("tight".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/InterTight-Bold.ttf"))));
    f.font_data.insert("tight-semi".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/InterTight-SemiBold.ttf"))));
    let fallback = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "inter".into());
    f.families.insert(FontFamily::Name("bold".into()), std::iter::once("inter-bold".to_string()).chain(fallback.iter().cloned()).collect());
    f.families.insert(FontFamily::Name("display".into()), std::iter::once("tight".to_string()).chain(fallback.iter().cloned()).collect());
    f.families.insert(FontFamily::Name("title".into()), std::iter::once("tight".to_string()).chain(fallback.iter().cloned()).collect());
    f.families.insert(FontFamily::Name("ui".into()), std::iter::once("tight-semi".to_string()).chain(fallback.iter().cloned()).collect());
    f
}

/// The desktop window: 1480 x 920 to start (`RB_WINDOW=WxH` sets another size; a phone-sized one
/// shows the phone layouts), no smaller than the desktop layouts need unless asked for.
pub fn run_desktop() -> eframe::Result<()> {
    let size = std::env::var("RB_WINDOW").ok().and_then(|v| { let (w, h) = v.split_once('x')?; Some([w.parse().ok()?, h.parse().ok()?]) }).unwrap_or([1480.0f32, 920.0]);
    let min = if size[0] < 1120.0 || size[1] < 740.0 { [320.0, 320.0] } else { [1120.0, 740.0] };
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Riftbound — Practice Simulator").with_inner_size(size).with_min_inner_size(min),
        ..Default::default()
    };
    start(opts)
}

fn start(opts: eframe::NativeOptions) -> eframe::Result<()> {
    eframe::run_native("Riftbound", opts, Box::new(|cc| {
        cc.egui_ctx.set_fonts(fonts());
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        Ok(Box::new(app::App::new()))
    }))
}

/// The iPhone app's entry point, called from `main.m` in the Xcode project. It never returns:
/// UIKit runs the app until the system ends it.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn riftbound_main() {
    let opts = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_title("Riftbound"), ..Default::default() };
    if let Err(e) = start(opts) { eprintln!("Riftbound couldn't start: {e}"); }
}
