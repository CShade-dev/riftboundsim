# egui-winit 0.37.0, patched

The crates.io source of egui-winit 0.37.0 with one change, in `key_from_winit_key` (src/lib.rs):
the character "\n" (or "\r") becomes `egui::Key::Enter`.

Why: on iPhone, winit 0.30 delivers the on-screen keyboard's Return key through UIKeyInput's
`insertText:` as the text "\n", with `Key::Character("\n")`. egui-winit drops control characters
as text and has no key named "\n", so Return did nothing: no new line in the deck import box, and
nothing submitted. Desktop platforms send `NamedKey::Enter`, so they don't change.

Remove the `[patch.crates-io]` entry in the workspace Cargo.toml (and this folder) once egui-winit
handles it upstream.
