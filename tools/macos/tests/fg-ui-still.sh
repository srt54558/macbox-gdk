#!/bin/sh
# Run the bridge's `MACBOX_FG_AUTO_UI=zero-motion` code on a synthetic pan:
# a scene that moves 6 pixels a frame under still text. The text must get
# zero motion as a whole and the real frame's pixels in the generated frame,
# a flat moving band must not count as UI, and the mask must run out after
# the hold. Still pixels in a block without contrast must not count. With `MACBOX_FG_AUTO_UI_STILL=0` the scene between the strokes
# keeps its motion (what tore the text). Needs a Metal device; no game files.
set -eu
cd "$(dirname "$0")/../../.."
tmp=$(mktemp -d "${TMPDIR:-/tmp}/macbox-still.XXXXXX")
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
// Text: 2 of every 5 columns, white. Lower down a flat band, and two flat
// areas side by side that do not follow the motion (as where the motion read
// is wrong): still pixels without a contrast in their block.
static int text_at(int x, int y) { return x >= 48 && x < 96 && y >= 32 && y < 48 && x % 5 < 2; }
static uint32_t scene(int x, int y)
{
    if (y >= 96 && y < 112) return 0xff606060u;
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
        for (int x = 0; x < W; x++)
            px[y * W + x] = text && text_at(x, y) ? 0xffffffffu
                : y >= 112 && y < 120 ? (x < 120 ? 0xff606060u : 0xffc0c0c0u) : scene(x + shift, y);
    [t replaceRegion:MTLRegionMake2D(0, 0, W, H) mipmapLevel:0 withBytes:px bytesPerRow:W * 4];
}
static void fill_mv(id<MTLTexture> t, float mx)
{
    static float mv[MW * MH * 2];
    for (int i = 0; i < MW * MH; i++) { mv[i * 2] = mx; mv[i * 2 + 1] = 0.0f; }
    [t replaceRegion:MTLRegionMake2D(0, 0, MW, MH) mipmapLevel:0 withBytes:mv bytesPerRow:MW * 8];
}
int main(int argc, char **argv)
{
    @autoreleasepool {
        assert(argc == 2);
        int still = atoi(argv[1]);
        device = MTLCreateSystemDefaultDevice();
        assert(device);
        fence = [device newFence];
        id<MTLCommandQueue> queue = [device newCommandQueue];
        MTLTextureUsage rw = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite;
        id<MTLTexture> prev = tex(MTLPixelFormatRGBA8Unorm, W, H, MTLTextureUsageShaderRead);
        id<MTLTexture> cur = tex(MTLPixelFormatRGBA8Unorm, W, H, MTLTextureUsageShaderRead);
        id<MTLTexture> interp = tex(MTLPixelFormatRGBA8Unorm, W, H, MTLTextureUsageShaderRead);
        id<MTLTexture> comp = tex(MTLPixelFormatRGBA8Unorm, W, H, MTLTextureUsageShaderRead | MTLTextureUsageRenderTarget);
        id<MTLTexture> mv = tex(MTLPixelFormatRG32Float, MW, MH, MTLTextureUsageShaderRead);
        id<MTLTexture> zm = tex(MTLPixelFormatRG32Float, MW, MH, rw);
        id<MTLTexture> mask = tex(MTLPixelFormatR8Unorm, BW, BH, MTLTextureUsageShaderRead);
        static uint32_t magenta[W * H], got[W * H], want[W * H];
        static float m[MW * MH * 2];
        static uint8_t mk[BW * BH];
        for (int i = 0; i < W * H; i++) magenta[i] = 0xffff00ffu;
        [interp replaceRegion:MTLRegionMake2D(0, 0, W, H) mipmapLevel:0 withBytes:magenta bytesPerRow:W * 4];
        // The scene moved 6 pixels (4 motion texels, read at scale 1) under still text.
        int masked = 0;
        for (int frame = 0; frame < 11; frame++) {
            // Frame 0: 6 pixels; 1 to 9: at rest; 10: 48 pixels (32 motion texels).
            int pan = frame == 0, fast = frame == 10;
            fill(prev, 0, 1);
            fill(cur, pan ? 6 : fast ? 48 : 0, 1);
            fill_mv(mv, pan ? 4.0f : fast ? 32.0f : 0.0f);
            NSMutableArray *retain = [NSMutableArray new];
            id<MTLCommandBuffer> cb = [queue commandBuffer];
            assert(fg_zm_encode(cb, prev, cur, mv, zm, 1.0f, 1.0f, retain));
            int composited = fg_ui_composite(cb, interp, cur, comp);
            assert(composited == still);
            id<MTLBlitCommandEncoder> b = [cb blitCommandEncoder];
            [b waitForFence:fence];
            [b copyFromTexture:fg_ui_mask sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0)
                    sourceSize:MTLSizeMake(BW, BH, 1) toTexture:mask destinationSlice:0 destinationLevel:0
             destinationOrigin:MTLOriginMake(0, 0, 0)];
            [b endEncoding];
            [cb commit];
            [cb waitUntilCompleted];
            assert(cb.status == MTLCommandBufferStatusCompleted);
            [mask getBytes:mk bytesPerRow:BW fromRegion:MTLRegionMake2D(0, 0, BW, BH) mipmapLevel:0];
            [zm getBytes:m bytesPerRow:MW * 8 fromRegion:MTLRegionMake2D(0, 0, MW, MH) mipmapLevel:0];
            masked = 0;
            for (int i = 0; i < BW * BH; i++) masked += mk[i] != 0;
            if (fast) {
                // 48 pixels: the text still, and only it.
                for (int bx = 0; bx < BW; bx++) {
                    int in = bx >= 12 && bx < 24, off = bx < 9 || bx >= 27;
                    if (still && in) assert(mk[9 * BW + bx]);
                    if (!still || off) assert(!mk[9 * BW + bx]);
                    assert(!mk[20 * BW + bx] && !mk[28 * BW + bx]);
                }
                continue;
            }
            if (!pan) {
                // A still scene: nothing new is UI, and the mask is held 8 frames.
                assert(still ? (frame <= 8 ? mk[9 * BW + 15] : !masked) : !masked);
                continue;
            }
            // The gap between two strokes (x 52..54) and a stroke (x 50, 51), in motion texels.
            const float *gap = &m[(26 * MW + 35) * 2], *stroke = &m[(26 * MW + 33) * 2];
            assert(stroke[0] == 0.0f);
            // Far from the text the scene keeps its motion; the flat band is still (as before).
            assert(m[(10 * MW + 120) * 2] == 4.0f && m[(70 * MW + 120) * 2] == 0.0f);
            if (!still) {
                // What tore the text: the scene between its strokes moves.
                assert(gap[0] == 4.0f && !masked);
                continue;
            }
            assert(gap[0] == 0.0f);
            // The text's blocks (12..23, 8..11) are masked, with the dilation
            // around them; the moving scene and the flat band are not.
            for (int by = 0; by < BH; by++)
                for (int bx = 0; bx < BW; bx++) {
                    int in = bx >= 12 && bx < 24 && by >= 8 && by < 12;
                    int far = bx < 9 || bx >= 27 || by < 5 || by >= 15;
                    if (in) assert(mk[by * BW + bx]);
                    if (far) assert(!mk[by * BW + bx]);
                }
            // The generated frame shows the real frame's text and the gaps
            // between its strokes; away from it, the interpolated image.
            [comp getBytes:got bytesPerRow:W * 4 fromRegion:MTLRegionMake2D(0, 0, W, H) mipmapLevel:0];
            [cur getBytes:want bytesPerRow:W * 4 fromRegion:MTLRegionMake2D(0, 0, W, H) mipmapLevel:0];
            for (int y = 32; y < 48; y++)
                for (int x = 48; x < 96; x++) assert(got[y * W + x] == want[y * W + x]);
            assert(got[10 * W + 200] == 0xffff00ffu && got[108 * W + 60] == 0xffff00ffu);
        }
    }
    return 0;
}
SRC
} > "$tmp/still.m"
cc -fobjc-arc -Wall -Wno-unused-function -Wno-unused-variable -x objective-c "$tmp/still.m" \
    -framework Metal -framework Foundation -o "$tmp/still"
unset MACBOX_FG_AUTO_UI_STILL MACBOX_FG_AUTO_UI_HOLD MACBOX_FG_AUTO_UI_DILATE
"$tmp/still" 1 2> "$tmp/log"
grep -q 'ui zero-motion: still UI in a moving scene' "$tmp/log"
MACBOX_FG_AUTO_UI_STILL=0 "$tmp/still" 0 2> /dev/null
echo "fg-ui-still: ok"
