# iPhone build

On a Mac with Xcode: `./ios/build.sh`, then pick your Apple ID under Signing & Capabilities and press Run. The full steps are in the main README under **iPhone**.

- `build.sh` builds the Rust app as `build/device/librbapp.a` (and `build/sim/` with `sim`), then makes `Riftbound.xcodeproj` from `project.yml` with XcodeGen.
- `Riftbound/main.m` is the whole native side: it calls `riftbound_main` in the library. It also gives the app the scene life cycle, which apps built with the iOS 27 SDK (Xcode 27) need to launch at all: `Info.plist` declares one scene with `RBSceneDelegate`, and since winit 0.30 makes its window without a scene, `main.m` puts that window (class `WinitUIWindow`) in the app's scene as it's created. When eframe moves to a winit with its own scene support, this part of `main.m` and the scene manifest can go.
- Linked frameworks and libraries (`project.yml`) are the ones `cargo rustc ... --crate-type staticlib -- --print native-static-libs` lists for `librbapp.a`.
- `Info.plist`: iPhone only, iOS 16+, upright and both sideways orientations, files visible in the Files app.
- The app icon is `Riftbound/Assets.xcassets/AppIcon.appiconset/icon-1024.png`; swap it for your own 1024×1024 PNG if you like.
