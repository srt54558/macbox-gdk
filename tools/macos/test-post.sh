#!/bin/sh
# GPU check and cost of MACBOX_POST (tools/macos/metal-bridge-post.sh) on the
# host GPU, without a title: compiles the look pass exactly as the bridge
# does, draws a 2560x1440 picture into drawables of several sizes and prints
# the GPU time per frame of the plain present and of each look.
#   tools/macos/test-post.sh [picture.png [out_dir]]
# With a picture, out_dir gets one PNG per look (at 2560x1440) to compare by eye.
# Checks: the grain changes every frame and averages out (no colour shift),
# an empty MACBOX_POST is off, and presets parse.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
sh "$root/tools/macos/metal-bridge-post.sh" > "$dir/post.inc"
awk '/^static NSString \*const PRESENT_SOURCE = @/{f=1} f{print} f && /";$/{exit}' "$root/tools/macos/metal-bridge.sh" > "$dir/present.inc"
cat > "$dir/t.m" <<'EOF'
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <ImageIO/ImageIO.h>
#import <CoreServices/CoreServices.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <math.h>
static id<MTLDevice> device;
#include "present.inc"
#include "post.inc"

static id<MTLTexture> load_png(const char *path, int *w, int *h)
{
    CFURLRef url = CFURLCreateFromFileSystemRepresentation(NULL, (const UInt8 *)path, strlen(path), false);
    CGImageSourceRef src = CGImageSourceCreateWithURL(url, NULL);
    CFRelease(url);
    if (!src) return nil;
    CGImageRef img = CGImageSourceCreateImageAtIndex(src, 0, NULL);
    CFRelease(src);
    if (!img) return nil;
    const int W = 2560, H = 1440;
    uint8_t *px = calloc((size_t)W * H, 4);
    CGColorSpaceRef cs = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx = CGBitmapContextCreate(px, W, H, 8, W * 4, cs, kCGImageAlphaNoneSkipLast | kCGBitmapByteOrder32Big);
    CGContextSetInterpolationQuality(ctx, kCGInterpolationHigh);
    CGContextDrawImage(ctx, CGRectMake(0, 0, W, H), img);
    MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm width:W height:H mipmapped:NO];
    id<MTLTexture> t = [device newTextureWithDescriptor:td];
    [t replaceRegion:MTLRegionMake2D(0, 0, W, H) mipmapLevel:0 withBytes:px bytesPerRow:W * 4];
    CGContextRelease(ctx); CGColorSpaceRelease(cs); CGImageRelease(img); free(px);
    *w = W; *h = H;
    return t;
}

static id<MTLTexture> synthetic(int W, int H)
{
    uint8_t *px = malloc((size_t)W * H * 4);
    for (int y = 0; y < H; y++) for (int x = 0; x < W; x++) {
        uint8_t *p = px + ((size_t)y * W + x) * 4;
        float g = (float)x / (W - 1);
        int band = y * 4 / H;
        p[0] = (uint8_t)(255 * g * (band != 1)); p[1] = (uint8_t)(255 * g * (band != 2)); p[2] = (uint8_t)(255 * g * (band != 3)); p[3] = 255;
        if (((x / 64) + (y / 64)) % 7 == 0) { p[0] = p[1] = p[2] = 128; }
    }
    MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm width:W height:H mipmapped:NO];
    id<MTLTexture> t = [device newTextureWithDescriptor:td];
    [t replaceRegion:MTLRegionMake2D(0, 0, W, H) mipmapLevel:0 withBytes:px bytesPerRow:W * 4];
    free(px);
    return t;
}

static id<MTLTexture> target(int W, int H)
{
    MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm width:W height:H mipmapped:NO];
    td.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
    td.storageMode = MTLStorageModePrivate;
    return [device newTextureWithDescriptor:td];
}

static void set_post(const char *spec)
{
    if (spec) setenv("MACBOX_POST", spec, 1); else unsetenv("MACBOX_POST");
    post_state = -1;
    post_enabled();
}

// GPU ms per frame: `n` passes of one picture draw each, best of 5 batches.
static double time_draws(id<MTLCommandQueue> q, id<MTLRenderPipelineState> plain, id<MTLTexture> src, id<MTLTexture> dst, int n)
{
    double best = 1e9;
    for (int rep = 0; rep < 6; rep++) {
        id<MTLCommandBuffer> cb = [q commandBuffer];
        for (int i = 0; i < n; i++) {
            MTLRenderPassDescriptor *rp = [MTLRenderPassDescriptor renderPassDescriptor];
            rp.colorAttachments[0].texture = dst;
            rp.colorAttachments[0].loadAction = MTLLoadActionDontCare;
            rp.colorAttachments[0].storeAction = MTLStoreActionStore;
            id<MTLRenderCommandEncoder> e = [cb renderCommandEncoderWithDescriptor:rp];
            MTLViewport vp = { 0, 0, dst.width, dst.height, 0, 1 };
            present_picture(e, plain, src, &vp);
            [e endEncoding];
        }
        [cb commit];
        [cb waitUntilCompleted];
        double ms = (cb.GPUEndTime - cb.GPUStartTime) * 1e3 / n;
        if (rep > 0 && ms < best) best = ms;
    }
    return best;
}

static uint8_t *render_read(id<MTLCommandQueue> q, id<MTLRenderPipelineState> plain, id<MTLTexture> src, int W, int H)
{
    MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm width:W height:H mipmapped:NO];
    td.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
    td.storageMode = MTLStorageModeShared;
    id<MTLTexture> t = [device newTextureWithDescriptor:td];
    id<MTLCommandBuffer> cb = [q commandBuffer];
    MTLRenderPassDescriptor *rp = [MTLRenderPassDescriptor renderPassDescriptor];
    rp.colorAttachments[0].texture = t;
    rp.colorAttachments[0].loadAction = MTLLoadActionClear;
    rp.colorAttachments[0].storeAction = MTLStoreActionStore;
    id<MTLRenderCommandEncoder> e = [cb renderCommandEncoderWithDescriptor:rp];
    MTLViewport vp = { 0, 0, W, H, 0, 1 };
    present_picture(e, plain, src, &vp);
    [e endEncoding];
    [cb commit];
    [cb waitUntilCompleted];
    uint8_t *px = malloc((size_t)W * H * 4);
    [t getBytes:px bytesPerRow:W * 4 fromRegion:MTLRegionMake2D(0, 0, W, H) mipmapLevel:0];
    return px;
}

static void write_png(const char *path, const uint8_t *bgra, int W, int H)
{
    uint8_t *rgba = malloc((size_t)W * H * 4);
    for (size_t i = 0; i < (size_t)W * H; i++) { rgba[4*i] = bgra[4*i+2]; rgba[4*i+1] = bgra[4*i+1]; rgba[4*i+2] = bgra[4*i]; rgba[4*i+3] = 255; }
    CGColorSpaceRef cs = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx = CGBitmapContextCreate(rgba, W, H, 8, W * 4, cs, kCGImageAlphaNoneSkipLast | kCGBitmapByteOrder32Big);
    CGImageRef img = CGBitmapContextCreateImage(ctx);
    CFURLRef url = CFURLCreateFromFileSystemRepresentation(NULL, (const UInt8 *)path, strlen(path), false);
    CGImageDestinationRef d = CGImageDestinationCreateWithURL(url, kUTTypePNG, 1, NULL);
    CGImageDestinationAddImage(d, img, NULL);
    CGImageDestinationFinalize(d);
    CFRelease(d); CFRelease(url); CGImageRelease(img); CGContextRelease(ctx); CGColorSpaceRelease(cs); free(rgba);
}

int main(int argc, char **argv)
{
    @autoreleasepool {
        device = MTLCreateSystemDefaultDevice();
        id<MTLCommandQueue> q = [device newCommandQueue];
        NSError *err = nil;
        id<MTLLibrary> lib = [device newLibraryWithSource:PRESENT_SOURCE options:nil error:&err];
        MTLRenderPipelineDescriptor *d = [MTLRenderPipelineDescriptor new];
        d.vertexFunction = [lib newFunctionWithName:@"present_vertex"];
        d.fragmentFunction = [lib newFunctionWithName:@"present_fragment"];
        d.colorAttachments[0].pixelFormat = MTLPixelFormatBGRA8Unorm;
        id<MTLRenderPipelineState> plain = [device newRenderPipelineStateWithDescriptor:d error:&err];
        if (!plain) { printf("present pipeline: %s\n", err.description.UTF8String); return 1; }
        int W = 2560, H = 1440;
        id<MTLTexture> src = argc > 1 ? load_png(argv[1], &W, &H) : synthetic(W, H);
        if (!src) { printf("cannot read %s\n", argv[1]); return 1; }
        int fails = 0;

        set_post("");
        if (post_state != 0) { printf("FAIL: empty MACBOX_POST is on\n"); fails++; }
        set_post("film");
        if (post_cfg.grain != 0.04f || post_cfg.vignette != 0.25f || post_cfg.soften != 0.3f) { printf("FAIL: film preset\n"); fails++; }
        set_post("crt,ca:0");
        if (post_cfg.ca != 0.0f || post_cfg.scan <= 0.0f) { printf("FAIL: later items override presets\n"); fails++; }
        set_post("grain:0.04");
        if (!make_post_pipeline()) { printf("FAIL: post pipeline\n"); return 1; }

        // Grain: new every frame, no mean shift on a flat mid-grey picture.
        id<MTLTexture> grey;
        {
            MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm width:512 height:512 mipmapped:NO];
            grey = [device newTextureWithDescriptor:td];
            uint8_t *px = malloc(512 * 512 * 4); memset(px, 128, 512 * 512 * 4);
            [grey replaceRegion:MTLRegionMake2D(0, 0, 512, 512) mipmapLevel:0 withBytes:px bytesPerRow:512 * 4];
            free(px);
        }
        set_post("grain:0.04,grainsize:1");
        uint8_t *a = render_read(q, plain, grey, 512, 512), *b = render_read(q, plain, grey, 512, 512);
        double sum = 0, sum2 = 0; int same = 0;
        for (int i = 0; i < 512 * 512; i++) {
            double v = a[4 * i + 1] - 128.0; sum += v; sum2 += v * v;
            same += a[4 * i + 1] == b[4 * i + 1];
        }
        double mean = sum / (512 * 512), sd = sqrt(sum2 / (512 * 512) - mean * mean);
        printf("grain 0.04 on mid-grey: mean %+.3f, sd %.2f levels, pixels equal in two frames %.1f%%\n", mean, sd, 100.0 * same / (512 * 512));
        if (fabs(mean) > 0.6) { printf("FAIL: grain shifts the mean\n"); fails++; }
        if (sd < 2.0 || sd > 10.0) { printf("FAIL: grain strength off\n"); fails++; }
        if (same > 512 * 512 / 4) { printf("FAIL: grain does not change per frame\n"); fails++; }
        free(a); free(b);

        static const char *looks[][2] = {
            { "plain", NULL },
            { "film", "grain:0.04,vignette:0.25,soften:0.3" },
            { "grain", "grain:0.04" },
            { "film+ca+grade", "grain:0.04,vignette:0.25,soften:0.3,ca:1.5,sat:0.9,contrast:1.05,warmth:0.15" },
            { "crt", "crt" },
            { "vhs", "vhs" },
            { "psx", "psx" },
        };
        static const int sizes[][2] = { { 2560, 1440 }, { 3840, 2160 }, { 1920, 1080 } };
        printf("%s, picture %dx%d; GPU ms per frame (best of 5 batches of 60 draws)\n", device.name.UTF8String, W, H);
        printf("%-16s", "look");
        for (int s = 0; s < 3; s++) printf("  %4dx%-4d  delta", sizes[s][0], sizes[s][1]);
        printf("\n");
        double base[3] = { 0 };
        for (size_t l = 0; l < sizeof(looks) / sizeof(looks[0]); l++) {
            set_post(looks[l][1]);
            printf("%-16s", looks[l][0]);
            for (int s = 0; s < 3; s++) {
                id<MTLTexture> dst = target(sizes[s][0], sizes[s][1]);
                double ms = time_draws(q, plain, src, dst, 60);
                if (l == 0) base[s] = ms;
                printf("  %8.3f  %+6.3f", ms, ms - base[s]);
            }
            printf("\n");
            if (argc > 2) {
                char path[1024];
                snprintf(path, sizeof(path), "%s/%s.png", argv[2], looks[l][0]);
                uint8_t *px = render_read(q, plain, src, 2560, 1440);
                write_png(path, px, 2560, 1440);
                free(px);
            }
        }
        if (fails) printf("%d check(s) failed\n", fails); else printf("checks passed\n");
        return fails != 0;
    }
}
EOF
clang -fobjc-arc -Wall -Wno-unused-function -Wno-unused-variable -I"$dir" -framework Metal -framework QuartzCore -framework Foundation \
    -framework CoreGraphics -framework ImageIO -framework CoreServices "$dir/t.m" -o "$dir/t"
"$dir/t" "$@"
