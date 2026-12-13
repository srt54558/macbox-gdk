#!/bin/sh
# Run the bridge's `MACBOX_FG_AUTO_UI=mask` pre-UI code on a synthetic title
# that resolves its scene into the presented texture with one draw and then
# composites its UI layer over it with a second pass: the marks of both
# passes, in the order the passes run. `MACBOX_FG_AUTO_UI_PRE=pass` (default)
# must settle on the copy the first pass left (the scene without the UI)
# after one frame, show no interpolated frame while the copy is missing, mask
# only the UI, and leave the rest of the generated frame to the interpolator.
# With `before` the copy is the texture's old image, and a moving scene is
# masked whole. Needs a Metal device; no game files.
set -eu
cd "$(dirname "$0")/../../.."
tmp=$(mktemp -d "${TMPDIR:-/tmp}/macbox-preorder.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
{
    cat <<'SRC'
#import <Metal/Metal.h>
#include <assert.h>
#include <math.h>
#include <os/lock.h>
#include <stdatomic.h>
#include <strings.h>
typedef uint64_t u64;
static id<MTLDevice> device;
static id<MTLFence> fence;
static u64 now_ns(void) { return 0; }
static void make_resident(id<MTLAllocation> a) { (void)a; }
static void unmake_resident(id<MTLAllocation> a) { (void)a; }
static void commit_residency_added(int m, u64 *a, u64 *b, u64 *c, u64 *d, u64 *e) { (void)m; (void)a; (void)b; (void)c; (void)d; (void)e; }
SRC
    sed -n '/^static id<MTLTexture> mfx_ensure_private_tex(/,/^}/p' tools/macos/metal-bridge.sh
    sh tools/macos/metal-bridge-fg-auto.sh
    cat <<'SRC'
enum { W = 240, H = 144, MW = 160, MH = 96, BW = W / 4, BH = H / 4 };
// The UI layer: text, 2 of every 5 columns, white.
static int text_at(int x, int y) { return x >= 48 && x < 96 && y >= 32 && y < 48 && x % 5 < 2; }
static uint32_t scene(int x, int y)
{
    uint32_t h = (uint32_t)x * 0x9e3779b1u ^ (uint32_t)y * 0x85ebca6bu;
    h ^= h >> 15; h *= 0x2c1b3c6du; h ^= h >> 12;
    return 0xff000000u | (h & 0x00e0e0e0u);
}
static id<MTLTexture> tex(MTLPixelFormat f, int w, int h, MTLTextureUsage u)
{
    MTLTextureDescriptor *d = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:f width:w height:h mipmapped:NO];
    d.storageMode = MTLStorageModeShared;
    d.usage = u;
    id<MTLTexture> t = [device newTextureWithDescriptor:d];
    assert(t);
    return t;
}
static void fill(id<MTLTexture> t, int shift, int text)
{
    static uint32_t px[W * H];
    for (int y = 0; y < H; y++)
        for (int x = 0; x < W; x++) px[y * W + x] = text && text_at(x, y) ? 0xffffffffu : scene(x + shift, y);
    [t replaceRegion:MTLRegionMake2D(0, 0, W, H) mipmapLevel:0 withBytes:px bytesPerRow:W * 4];
}
static id<MTLCommandQueue> queue;
// What `K_FG_PREUI` does with a mark: the copy it calls for, taken now.
static int mark(id<MTLTexture> p, int before, uint32_t draws, int by_shape)
{
    int pi = fg_preui_mark(by_shape ? 0 : (uintptr_t)(__bridge void *)p, before, draws);
    if (pi < 0) return pi;
    id<MTLTexture> dst = mfx_ensure_private_tex(&fg_preui_tex[pi], &fg_preui_w[pi], &fg_preui_h[pi], &fg_preui_fmt[pi],
                                                &fg_preui_usage[pi], p.width, p.height, p.pixelFormat,
                                                MTLTextureUsageShaderRead, nil);
    assert(dst);
    id<MTLCommandBuffer> cb = [queue commandBuffer];
    id<MTLBlitCommandEncoder> b = [cb blitCommandEncoder];
    [b copyFromTexture:p sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(W, H, 1)
             toTexture:dst destinationSlice:0 destinationLevel:0 destinationOrigin:MTLOriginMake(0, 0, 0)];
    [b endEncoding];
    [cb commit];
    [cb waitUntilCompleted];
    fg_preui_copied(pi, p, by_shape);
    return pi;
}
// One frame of the title, as its passes run: the scene's resolve (one
// draw) into `p`, then `ui_draws` draws of UI in a second pass (0: none).
// Returns the copies taken, bit 0 "after", bit 1 "before".
static int title_frame(id<MTLTexture> p, int shift, uint32_t first_draws, uint32_t ui_draws)
{
    int took = 0, pi;
    if ((pi = mark(p, 1, 0, 0)) >= 0) took |= 1 << pi;
    fill(p, shift, first_draws != 1);
    if ((pi = mark(p, 0, first_draws, 0)) >= 0) took |= 1 << pi;
    if (ui_draws) {
        if ((pi = mark(p, 1, 0, 0)) >= 0) took |= 1 << pi;
        fill(p, shift, 1);
        if ((pi = mark(p, 0, ui_draws, 0)) >= 0) took |= 1 << pi;
    }
    return took;
}
int main(int argc, char **argv)
{
    @autoreleasepool {
        assert(argc == 2);
        int forced_before = !strcmp(argv[1], "before");
        device = MTLCreateSystemDefaultDevice();
        assert(device);
        fence = [device newFence];
        queue = [device newCommandQueue];
        MTLTextureUsage rw = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite;
        id<MTLTexture> p = tex(MTLPixelFormatRGBA8Unorm, W, H, MTLTextureUsageShaderRead);
        id<MTLTexture> other = tex(MTLPixelFormatRGBA8Unorm, W, H, MTLTextureUsageShaderRead);
        id<MTLTexture> cur = tex(MTLPixelFormatRGBA8Unorm, W, H, MTLTextureUsageShaderRead);
        id<MTLTexture> prev = tex(MTLPixelFormatRGBA8Unorm, W, H, MTLTextureUsageShaderRead);
        id<MTLTexture> interp = tex(MTLPixelFormatRGBA8Unorm, W, H, MTLTextureUsageShaderRead);
        id<MTLTexture> comp = tex(MTLPixelFormatRGBA8Unorm, W, H, MTLTextureUsageShaderRead | MTLTextureUsageRenderTarget);
        id<MTLTexture> mv = tex(MTLPixelFormatRG32Float, MW, MH, rw);
        id<MTLTexture> mask = tex(MTLPixelFormatR8Unorm, BW, BH, MTLTextureUsageShaderRead);
        static uint32_t magenta[W * H], got[W * H], want[W * H];
        static uint8_t mk[BW * BH];
        for (int i = 0; i < W * H; i++) magenta[i] = 0xffff00ffu;
        [interp replaceRegion:MTLRegionMake2D(0, 0, W, H) mipmapLevel:0 withBytes:magenta bytesPerRow:W * 4];
        int alt = -1;
        fill(p, 0, 1);
        if (forced_before) {
            // `before`: only the copy before the first pass that runs, each frame.
            for (int f = 1; f <= 3; f++) {
                assert(title_frame(p, f * 6, 1, 1) == 2);
                assert(fg_preui_pick(p, &alt) == 2 && alt == -1);
                fg_preui_clear();
            }
        } else {
            // Frame 1: nothing is known, the copy before the first pass is taken;
            // the passes say "after": no pre-UI image for this frame.
            assert(title_frame(p, 6, 1, 1) == 2);
            assert(fg_preui_pick(p, &alt) == 0 && !fg_preui_stale());
            // Asked again in the same present: still none.
            assert(fg_preui_pick(p, &alt) == 0);
            fg_preui_clear();
            // From frame 2 on: the copy after the first pass, and only that one.
            for (int f = 2; f <= 4; f++) {
                assert(title_frame(p, f * 6, 1, 1) == 1);
                assert(fg_preui_pick(p, &alt) == 1 && alt == -1);
                fg_preui_clear();
            }
            // A copy of another texture does not pair with the presented one.
            assert(title_frame(other, 0, 1, 1) == 1);
            assert(fg_preui_pick(p, &alt) == 0 && fg_preui_stale());
            fg_preui_clear();
            // A pass without draws is not the first pass.
            assert(mark(p, 1, 0, 0) == -1 && mark(p, 0, 0, 0) == -1);
            assert(title_frame(p, 30, 1, 1) == 1);
            assert(fg_preui_pick(p, &alt) == 1);
            fg_preui_clear();
            // A frame whose resolve is the only pass: the scene and the UI
            // cannot be told apart in its copy; no pre-UI image, and no
            // interpolation of the final image either. Then "before".
            assert(title_frame(p, 36, 1, 0) == 1);
            assert(fg_preui_pick(p, &alt) == 0 && fg_preui_stale());
            fg_preui_clear();
            assert(title_frame(p, 42, 1, 0) == 2);
            assert(fg_preui_pick(p, &alt) == 2);
            fg_preui_clear();
            // A first pass with many draws already draws UI: "before" stays.
            assert(title_frame(p, 48, 30, 4) == 2);
            assert(fg_preui_pick(p, &alt) == 2);
            fg_preui_clear();
            // Back to resolve and composite, found by shape this time.
            assert(mark(p, 1, 0, 1) == 1 && mark(p, 0, 1, 1) == -1 && mark(p, 1, 0, 1) == -1 && mark(p, 0, 1, 1) == -1);
            assert(fg_preui_pick(other, &alt) == 0);
            fg_preui_clear();
            fill(p, 54, 0);
            assert(mark(p, 1, 0, 1) == -1 && mark(p, 0, 1, 1) == 0 && mark(p, 1, 0, 1) == -1 && mark(p, 0, 1, 1) == -1);
            assert(fg_preui_pick(other, &alt) == 1);
            fg_preui_clear();
            fill(p, 54, 1);
            assert(title_frame(p, 54, 1, 1) == 1);
        }
        // The frame after a 6-pixel pan: `p` is the final image (scene and
        // text), the copy is what `fg_preui_pick` names.
        fill(prev, 48, 0);
        if (forced_before) assert(title_frame(p, 54, 1, 1) == 2);
        int kind = fg_preui_pick(p, &alt);
        assert(kind == (forced_before ? 2 : 1));
        id<MTLTexture> pre = fg_preui_tex[kind - 1];
        static float m[MW * MH * 2];
        for (int i = 0; i < MW * MH; i++) { m[i * 2] = 4.0f; m[i * 2 + 1] = 0.0f; }
        [mv replaceRegion:MTLRegionMake2D(0, 0, MW, MH) mipmapLevel:0 withBytes:m bytesPerRow:MW * 8];
        NSMutableArray *retain = [NSMutableArray new];
        id<MTLCommandBuffer> cb = [queue commandBuffer];
        id<MTLBlitCommandEncoder> b = [cb blitCommandEncoder];
        [b copyFromTexture:pre sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(W, H, 1)
                 toTexture:cur destinationSlice:0 destinationLevel:0 destinationOrigin:MTLOriginMake(0, 0, 0)];
        [b updateFence:fence];
        [b endEncoding];
        id<MTLTexture> motion = nil;
        assert(fg_ui_prepare(cb, p, cur, nil, kind, mv, MTLTextureUsageShaderRead, retain, &motion));
        assert(motion && motion != mv);
        assert(fg_ui_composite(cb, interp, p, comp));
        fg_ui_between(cb, comp, p, prev, 0);
        b = [cb blitCommandEncoder];
        [b waitForFence:fence];
        [b copyFromTexture:fg_ui_mask sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0)
                sourceSize:MTLSizeMake(BW, BH, 1) toTexture:mask destinationSlice:0 destinationLevel:0
         destinationOrigin:MTLOriginMake(0, 0, 0)];
        [b endEncoding];
        [cb commit];
        [cb waitUntilCompleted];
        assert(cb.status == MTLCommandBufferStatusCompleted);
        [mask getBytes:mk bytesPerRow:BW fromRegion:MTLRegionMake2D(0, 0, BW, BH) mipmapLevel:0];
        [comp getBytes:got bytesPerRow:W * 4 fromRegion:MTLRegionMake2D(0, 0, W, H) mipmapLevel:0];
        [p getBytes:want bytesPerRow:W * 4 fromRegion:MTLRegionMake2D(0, 0, W, H) mipmapLevel:0];
        int masked = 0;
        for (int i = 0; i < BW * BH; i++) masked += mk[i] != 0;
        // The text keeps the real frame's pixels either way.
        for (int y = 32; y < 48; y++)
            for (int x = 48; x < 96; x++) assert(got[y * W + x] == want[y * W + x]);
        if (forced_before) {
            // The old image under a moving scene: all of it is masked, and
            // the generated frame is the real frame again.
            assert(masked == BW * BH);
            for (int i = 0; i < W * H; i++) assert(got[i] == want[i]);
        } else {
            // The text's blocks (12..23, 8..11) and the dilation around them,
            // nothing else; the rest is the interpolator's.
            for (int by = 0; by < BH; by++)
                for (int bx = 0; bx < BW; bx++) {
                    int in = bx >= 12 && bx < 24 && by >= 8 && by < 12;
                    int far = bx < 9 || bx >= 27 || by < 5 || by >= 15;
                    if (in) assert(mk[by * BW + bx]);
                    if (far) assert(!mk[by * BW + bx]);
                }
            assert(masked * 10 < BW * BH);
            assert(got[10 * W + 200] == 0xffff00ffu && got[100 * W + 60] == 0xffff00ffu && got[40 * W + 150] == 0xffff00ffu);
        }
    }
    return 0;
}
SRC
} > "$tmp/order.m"
cc -fobjc-arc -Wall -Wno-unused-function -Wno-unused-variable -x objective-c "$tmp/order.m" \
    -framework Metal -framework Foundation -o "$tmp/order"
unset MACBOX_FG_AUTO_UI_PRE MACBOX_FG_AUTO_UI_HOLD MACBOX_FG_AUTO_UI_DILATE MACBOX_FG_AUTO_UI_EPS MACBOX_FG_AUTO_UI_LOG
"$tmp/order" pass 2> "$tmp/log"
grep -q 'ui pre-ui image is the presented texture after its first pass (2 passes' "$tmp/log"
# Most of the generated frame differs from the real frame beside it.
awk '/ui generated frame 1:/ { for (i = 1; i <= NF; i++) if ($i == "in") v[++n] = $(i + 1) + 0 } END { exit !(n == 3 && v[2] > 80 && v[3] > 80) }' "$tmp/log"
MACBOX_FG_AUTO_UI_PRE=before "$tmp/order" before 2> "$tmp/log"
awk '/ui generated frame 1:/ { for (i = 1; i <= NF; i++) if ($i == "in") v[++n] = $(i + 1) + 0 } END { exit !(n == 3 && v[2] == 0) }' "$tmp/log"
echo "fg-ui-pass-order: ok"
