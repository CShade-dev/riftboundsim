//! Riftbound practice simulator: the app as a library, so the desktop binary (`main.rs`) and the
//! iPhone app (a static library the Xcode project links, entered at `riftbound_main`) share it.
pub mod app;
mod art;
mod awake;
mod content;
mod draw;
mod library;
mod link;
mod motion;
mod net;
pub mod platform;
mod prices;
mod replays;
mod sound;
mod stats;
mod topdecks;
mod vfx;
mod webdecks;

use std::sync::Arc;

// The AI's look-ahead copies game states constantly; mimalloc makes that about twice as fast as the
// system allocator (docs/QA.md, pass 15). Not on iOS, which keeps the system's.
#[cfg(not(target_os = "ios"))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn fonts() -> egui::FontDefinitions {
    use egui::{FontData, FontFamily};
    let mut f = egui::FontDefinitions::default();
    // Fraunces (soft, heavy: a static instance of the variable font) for display type and
    // numbers on game pieces; Barlow for reading text; Barlow Semi Condensed for labels and buttons
    f.font_data
        .insert("body".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Barlow-Medium.ttf"))));
    f.font_data
        .insert("body-bold".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Barlow-Bold.ttf"))));
    f.font_data.insert(
        "display".into(),
        Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Fraunces-SoftHeavy.ttf"))),
    );
    f.font_data.insert(
        "label".into(),
        Arc::new(FontData::from_static(include_bytes!("../assets/fonts/BarlowSemiCondensed-Bold.ttf"))),
    );
    // arrows, check marks and a star, which those faces don't have (a 3 KB subset of Inter Tight)
    f.font_data.insert(
        "symbols".into(),
        Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Symbols-InterTight.ttf"))),
    );
    let fallback: Vec<String> = std::iter::once("symbols".to_string())
        .chain(f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default())
        .collect();
    *f.families.get_mut(&FontFamily::Proportional).unwrap() =
        std::iter::once("body".to_string()).chain(fallback.iter().cloned()).collect();
    let family = |face: &str| std::iter::once(face.to_string()).chain(fallback.iter().cloned()).collect::<Vec<_>>();
    f.families.insert(FontFamily::Name("bold".into()), family("body-bold"));
    f.families.insert(FontFamily::Name("display".into()), family("display"));
    f.families.insert(FontFamily::Name("title".into()), family("display"));
    f.families.insert(FontFamily::Name("ui".into()), family("label"));
    f
}

/// The desktop window: 1480 x 920 to start (`RB_WINDOW=WxH` sets another size; a phone-sized one
/// shows the phone layouts), no smaller than the desktop layouts need unless asked for.
pub fn run_desktop() -> eframe::Result<()> {
    let size = std::env::var("RB_WINDOW")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some([w.parse().ok()?, h.parse().ok()?])
        })
        .unwrap_or([1480.0f32, 920.0]);
    let min = if size[0] < 1120.0 || size[1] < 740.0 { [320.0, 320.0] } else { [1120.0, 740.0] };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Riftbound Practice")
        .with_inner_size(size)
        .with_min_inner_size(min);
    // the app's icon on the window and the taskbar (a Mac's Dock takes it from the .app instead)
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")) {
        viewport = viewport.with_icon(icon);
    }
    let opts = eframe::NativeOptions { viewport, ..Default::default() };
    start(opts)
}

fn start(opts: eframe::NativeOptions) -> eframe::Result<()> {
    eframe::run_native(
        "Riftbound",
        opts,
        Box::new(|cc| {
            cc.egui_ctx.set_fonts(fonts());
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(app::App::new()))
        }),
    )
}

/// The iPhone app's entry point, called from `main.m` in the Xcode project. It never returns:
/// UIKit runs the app until the system ends it.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn riftbound_main() {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Riftbound"),
        ..Default::default()
    };
    if let Err(e) = start(opts) {
        eprintln!("Riftbound couldn't start: {e}");
    }
}
