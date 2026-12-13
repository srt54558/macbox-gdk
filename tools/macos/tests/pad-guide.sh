#!/bin/sh
# Run on macOS with the Command Line Tools installed.
# Exercise the bridge in a private copy. No Wine, game, window or input device.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
repo=$(CDPATH='' cd -- "$here/../../.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/macbox-pad.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/tools/macos/tests" "$tmp/home"
for file in "$repo"/tools/macos/metal-bridge*.sh "$repo"/tools/macos/metal-barrier-batch.sh; do
    cp "$file" "$tmp/tools/macos/"
done
cp "$repo/tools/macos/tests/fps-hud-corner.sh" "$tmp/tools/macos/tests/"
input="$repo/crates/gdk-hle/src/modules/gameinput.rs"
grep -Fq 'const MENU: u32 = 0x1;' "$input"
grep -Fq 'const VIEW: u32 = 0x2;' "$input"
cd "$tmp"
export HOME="$tmp/home" TMPDIR="$tmp/" CLANG_MODULE_CACHE_PATH="$tmp/clang-cache"
bridge=tools/macos/metal-bridge.sh
submit=tools/macos/metal-bridge-submit.sh
sh -n "$bridge"
sh tools/macos/tests/fps-hud-corner.sh
grep -Fq 'gp.buttonMenu.pressed) b |= 0x1;' "$submit"
grep -Fq 'gp.buttonOptions.pressed) b |= 0x2;' "$submit"
grep -Fq '((GCDualShockGamepad *)gp).touchpadButton.pressed) b |= 0x2;' "$submit"

# Run the actual first-present hook, key filter, layout and timeout. Capture
# callbacks instead of posting keys to AppKit or sleeping for the intro.
{
    cat <<'OBJC'
#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#include <assert.h>
#include <stdatomic.h>

static CALayer *layer;
static NSWindow *game;
static NSWindow *mouse_resolve_window_main(void) { return game; }
static int mfx_fg_enabled;
static void fgp_note(int kind, double at, double hold) { (void)kind; (void)at; (void)hold; }
static MTLDrawablePresentedHandler presented;
@interface Frame : NSObject
@end
@implementation Frame
- (void)addPresentedHandler:(MTLDrawablePresentedHandler)handler {
    assert(!presented);
    presented = handler;
}
@end

@interface Key : NSObject
@property unsigned short keyCode;
@property NSEventType type;
@property NSEventModifierFlags modifierFlags;
@property BOOL isARepeat;
@property(strong) NSWindow *window;
@end
static Key *(^filter)(Key *);
@implementation Key
+ (id)addLocalMonitorForEventsMatchingMask:(NSEventMask)mask handler:(Key *(^)(Key *))handler {
    assert(!filter && mask == (NSEventMaskKeyDown | NSEventMaskKeyUp));
    filter = handler;
    return nil;
}
@end

static dispatch_block_t expiry;
#define NSEvent Key
#define dispatch_async(q, block) do { assert((q) == dispatch_get_main_queue()); (block)(); } while (0)
#define dispatch_time(base, delta) (delta)
#define dispatch_after(t, q, block) do { assert(!expiry && (t) == 8 * NSEC_PER_SEC); \
    assert((q) == dispatch_get_main_queue()); expiry = (block); } while (0)
OBJC
    sed -n '/^static _Atomic int fps_overlay_state = -1;$/,/^\/\/ HUD detail mode/p' "$bridge"
    sed -n '/^static float fps_hud_scale(float target_h)$/,/^}/p' "$bridge"
    sed -n '/^static int fps_hud_corner(void)$/,/^}/p' "$bridge"
    sed -n '/^static CALayer \*pad_guide;$/,/^static id<MTLRenderPipelineState> make_present_pipeline(void)$/p' "$bridge" | sed '$d'
    sed -n '/^static void fgp_watch(/,/^}/p' "$bridge"
    cat <<'OBJC'
static void check_visible(BOOL visible) {
    assert(layer.sublayers.count == (NSUInteger)visible);
    assert((pad_guide != nil) == visible);
    if (pad_follow_hud) assert(fps_overlay_enabled() == visible);
    if (visible) {
        assert(pad_guide.superlayer == layer);
        assert(CGRectContainsRect(layer.bounds, pad_guide.frame));
    }
}
static void press(Key *e, NSEventModifierFlags mods, BOOL claimed) {
    e.modifierFlags = mods;
    e.type = NSEventTypeKeyDown;
    e.isARepeat = NO;
    CALayer *before = pad_guide;
    assert(filter(e) == (claimed ? nil : e));
    assert(claimed ? ((before == nil) != (pad_guide == nil)) : (before == pad_guide));
    CALayer *after = pad_guide;
    e.isARepeat = YES;
    assert(filter(e) == (claimed ? nil : e) && pad_guide == after);
    e.modifierFlags ^= NSEventModifierFlagOption;
    assert(filter(e) == (claimed ? nil : e) && pad_guide == after);
    e.isARepeat = NO;
    e.type = NSEventTypeKeyUp;
    assert(filter(e) == (claimed ? nil : e) && pad_guide == after);
}
int main(int argc, char **argv) {
    @autoreleasepool {
        assert(argc == 2);
        layer = [CALayer layer];
        layer.bounds = CGRectMake(0, 0, 1280, 720);
        game = (NSWindow *)[NSObject new];
        id<CAMetalDrawable> frame = (id)[Frame new];
        fgp_watch(nil, 0, 0);
        assert(!presented);
        fgp_watch(frame, 0, 0);
        fgp_watch(frame, 0, 0);
        check_visible(NO);
        assert(!filter && !expiry);
        if (!strcmp(argv[1], "off")) { assert(!presented); return 0; }
        assert(presented);
        presented(frame);
        presented = nil;
        BOOL linked = !strcmp(argv[1], "hud") || !strcmp(argv[1], "hud-on");
        assert(pad_follow_hud == linked);
        assert(filter && ((expiry != nil) == (!linked && strcmp(argv[1], "always") != 0)));
        Key *e = [Key new];
        e.window = game;
        e.keyCode = 97;
        if (!strcmp(argv[1], "hud")) {
            check_visible(NO);
            press(e, NSEventModifierFlagCommand, NO);
            check_visible(NO);
            press(e, NSEventModifierFlagFunction, YES);
        }
        check_visible(YES);
        CATextLayer *label = pad_guide.sublayers.firstObject;
        NSAttributedString *text = label.string;
        for (NSString *s in @[@"A = ×", @"B = ○", @"X = □", @"Y = △", @"LB = L1", @"RB = R1",
                              @"LT = L2", @"RT = R2", @"LS click = L3", @"RS click = R3",
                              @"View = Touchpad click", @"Menu = Options", @"F6"])
            assert([text.string containsString:s]);
        assert(text.size.width <= label.bounds.size.width && text.size.height <= label.bounds.size.height);
        int c = fps_hud_corner();
        NSMutableSet *colors = [NSMutableSet set];
        for (NSString *shape in @[@"×", @"○", @"□", @"△"])
            [colors addObject:[text attribute:NSForegroundColorAttributeName
                                     atIndex:[text.string rangeOfString:shape].location effectiveRange:nil]];
        assert(colors.count == 4);
        assert((CGRectGetMidX(pad_guide.frame) > 640) == (linked ? (c & 1) : !(c & 1)));
        if (linked) {
            for (int density = 1; density <= 2; ++density) {
                layer.contentsScale = density;
                pad_guide_update_main();
                CGFloat margin = (c & 2) ? CGRectGetMinY(pad_guide.frame) : 720 - CGRectGetMaxY(pad_guide.frame);
                assert(margin >= 39 * fps_hud_scale(720 * density) / density);
                check_visible(YES);
            }
            fps_overlay_toggle(); // existing FPS shortcut, synchronized on resize/present
            pad_guide_update_main();
            check_visible(NO);
            fps_overlay_toggle();
            pad_guide_update_main();
            check_visible(YES);
        }
        assert((CGRectGetMidY(pad_guide.frame) > 360) == ((c & 2) == 0));
        layer.geometryFlipped = YES;
        pad_guide_layout_main();
        assert((CGRectGetMidY(pad_guide.frame) > 360) == ((c & 2) != 0));
        layer.bounds = CGRectMake(0, 0, 210, 80);
        pad_guide_layout_main();
        check_visible(YES);
        for (int k = 0; k < 128; ++k) {
            if (k == 97) continue;
            e.keyCode = k;
            press(e, 0, NO);
        }
        e.keyCode = 97;
        press(e, NSEventModifierFlagCommand, NO);
        press(e, NSEventModifierFlagOption, NO);
        press(e, NSEventModifierFlagControl, NO);
        press(e, NSEventModifierFlagShift, NO);
        e.window = nil;
        press(e, 0, NO);
        e.window = game;
        if (!strcmp(argv[1], "timeout")) {
            expiry();
            expiry = nil;
        } else {
            press(e, 0, YES);
        }
        check_visible(NO);
        fgp_watch(frame, 0, 0);
        assert(!presented);
        check_visible(NO);
        mfx_fg_enabled = 1;
        fgp_watch(frame, 1, 0);
        assert(presented); // normal frame-generation statistics still registered
        check_visible(NO);
        press(e, NSEventModifierFlagFunction, YES);
        if (expiry) expiry(); // stale intro timer must not dismiss a manual guide
        check_visible(YES);
        press(e, 0, YES);
        check_visible(NO);
        if (!linked) assert(!fps_overlay_enabled());
    }
    return 0;
}
OBJC
} > check.m
/usr/bin/clang -mmacosx-version-min=15.0 -fobjc-arc -Wall -Wextra -Werror check.m \
    -framework AppKit -framework QuartzCore -framework Metal -o check
unset MACBOX_PAD_GUIDE MACBOX_FPS_HUD_CORNER MACBOX_METAL_FPS_OVERLAY
export MACBOX_FPS_HUD=0
./check off
MACBOX_PAD_GUIDE=0 ./check off
MACBOX_PAD_GUIDE='' ./check off
MACBOX_PAD_GUIDE=invalid ./check off
MACBOX_PAD_GUIDE=always ./check always
for corner in tl tr bl br; do
    MACBOX_FPS_HUD_CORNER=$corner MACBOX_PAD_GUIDE=1 ./check timeout
    MACBOX_FPS_HUD_CORNER=$corner MACBOX_PAD_GUIDE=hud ./check hud
    MACBOX_FPS_HUD_CORNER=$corner MACBOX_PAD_GUIDE=hud MACBOX_METAL_FPS_OVERLAY=1 ./check hud-on
done
MACBOX_PAD_GUIDE=1 ./check manual
WINE_SIGNING_IDENTITY=- MACBOX_BRIDGE_ARCH="${MACBOX_BRIDGE_ARCH:-$(uname -m)}" sh "$bridge" "$tmp/build" none
echo 'pad-guide: headless regressions and macOS bridge build passed'
