// The app's entry point. Everything else is the Rust library (librbapp.a): riftbound_main starts
// UIKit through winit and never returns.
//
// One more job here: the scene life cycle. Apps built with the iOS 27 SDK (Xcode 27) don't launch
// unless they use scenes, so Info.plist declares one (UIApplicationSceneManifest, with
// RBSceneDelegate below). winit 0.30 doesn't know about scenes: it makes its window with
// -initWithFrame: and never gives it one, and a window without a scene is never shown. So the
// window winit makes (class WinitUIWindow) is put in the app's scene: as it's made if the scene is
// already there, or when the scene connects.
#import <UIKit/UIKit.h>
#import <objc/runtime.h>

extern void riftbound_main(void);

static UIWindowScene *RBScene;   // the app's one scene, once connected
static NSHashTable *RBWaiting;   // winit windows made before it connected

static BOOL RBIsWinitWindow(UIWindow *w) { return [NSStringFromClass([w class]) isEqualToString:@"WinitUIWindow"]; }

static void RBAttach(UIWindow *w, UIWindowScene *scene) {
    if (w.windowScene == scene) return;
    w.windowScene = scene;
    w.frame = scene.coordinateSpace.bounds;
    [w makeKeyAndVisible];
}

@interface RBSceneDelegate : UIResponder <UIWindowSceneDelegate>
@property (strong, nonatomic) UIWindow *window;
@end

@implementation RBSceneDelegate
- (void)scene:(UIScene *)scene willConnectToSession:(UISceneSession *)session options:(UISceneConnectionOptions *)options {
    if (![scene isKindOfClass:[UIWindowScene class]]) return;
    RBScene = (UIWindowScene *)scene;
    for (UIWindow *w in RBWaiting.allObjects) { RBAttach(w, RBScene); self.window = w; }
    [RBWaiting removeAllObjects];
}
- (void)sceneDidDisconnect:(UIScene *)scene {
    if (scene == RBScene) RBScene = nil;
}
@end

@interface UIWindow (RBScene)
- (instancetype)rb_initWithFrame:(CGRect)frame;
@end

@implementation UIWindow (RBScene)
// Runs as -initWithFrame: (the two are swapped below), so this calls the original.
- (instancetype)rb_initWithFrame:(CGRect)frame {
    UIWindow *w = [self rb_initWithFrame:frame];
    if (w != nil && RBIsWinitWindow(w) && w.windowScene == nil) {
        if (RBScene != nil) {
            w.windowScene = RBScene;
            w.frame = RBScene.coordinateSpace.bounds;
            RBSceneDelegate *d = (RBSceneDelegate *)RBScene.delegate;
            if ([d isKindOfClass:[RBSceneDelegate class]]) d.window = w;
        } else {
            [RBWaiting addObject:w];
        }
    }
    return w;
}
@end

// Swap -initWithFrame: on UIWindow (adding it there first if UIWindow only inherits it, so UIView
// itself is never touched).
static void RBHookWindows(void) {
    Class c = [UIWindow class];
    SEL o = @selector(initWithFrame:), s = @selector(rb_initWithFrame:);
    Method om = class_getInstanceMethod(c, o), sm = class_getInstanceMethod(c, s);
    if (class_addMethod(c, o, method_getImplementation(sm), method_getTypeEncoding(sm))) {
        class_replaceMethod(c, s, method_getImplementation(om), method_getTypeEncoding(om));
    } else {
        method_exchangeImplementations(om, sm);
    }
}

int main(int argc, char *argv[]) {
    (void)argc; (void)argv;
    @autoreleasepool {
        RBWaiting = [NSHashTable weakObjectsHashTable];
        RBHookWindows();
    }
    riftbound_main();
    return 0;
}
