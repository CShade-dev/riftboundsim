# winit 0.30.13, patched

The crates.io source of winit 0.30.13 with one change, on iOS only
(`src/platform_impl/ios/window.rs`): `inner_size()` and `inner_position()` give the whole window,
the same as `outer_size()` and `outer_position()`, instead of the window's safe area.

Why: eframe 0.37 makes its wgpu drawing surface `inner_size()` big, but egui-winit lays egui out
over `outer_size()` on iOS (the whole screen, with the safe area passed separately as insets). On an
iPhone with a notch or Dynamic Island the surface was smaller than the screen and got stretched over
it: upright, everything was drawn about 10% too tall and the bottom of the screen (the tab bar)
was cut off; sideways, too wide. Touches were in whole-screen coordinates, so they missed what was
drawn. With both sizes the whole window, the surface, the layout and the touches agree, and the app
keeps its content out of the notch and home indicator using egui's safe-area insets.

Remove the `[patch.crates-io]` entry in the workspace Cargo.toml (and this folder) once eframe's
winit sizes the surface from the whole window (winit 0.31 changes this API).
