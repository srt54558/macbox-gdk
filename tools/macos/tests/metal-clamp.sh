#!/bin/sh
# Run the bridge kernel directly, including oversized inputs that should
# never be submitted as real draws. Check the first byte after the output.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/macbox-clamp.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
{
    cat <<'SRC'
#import <Metal/Metal.h>
#include <assert.h>
typedef uint64_t u64;
SRC
    sed -n '/^\/\/ The command stream:/,/^};/p; /^static const u64 K_BARRIER_NO_IND =/p; /^static const u64 K_DISPATCH_WRITE_BUF =/p; /^static const u64 K_DISPATCH_HAS_WRITE_MASK =/p; /^static const u64 K_DISPATCH_WRITE_TYPED =/p; /^static int dispatch_may_write_buffers(/,/^}/p; /^static u64 clamp_record_bytes(/,/^}/p; /^static const char \*CLAMP_SOURCE =/,/^    "}\\n";/p; /^struct clamp_job {/,/^};/p; /^static u64 clamp_dispatches(/,/^}/p' "$root/metal-bridge.sh"
    cat <<'SRC'
static u64 o_args(id<MTLBuffer> b) { return (u64)(uintptr_t)(__bridge void *)b; }
int main(void) {
    @autoreleasepool {
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
        NSError *err = nil;
        id<MTLLibrary> lib = [dev newLibraryWithSource:@(CLAMP_SOURCE) options:nil error:&err];
        if (!lib) NSLog(@"%@", err);
        assert(lib);
        id<MTLComputePipelineState> pipe = [dev newComputePipelineStateWithFunction:
            [lib newFunctionWithName:@"clamp_batch"] error:&err];
        assert(pipe && pipe.threadExecutionWidth == 32);
        id<MTLCommandQueue> queue = [dev newCommandQueue];
        id<MTLBuffer> buf = [dev newBufferWithLength:16384 options:MTLResourceStorageModeShared];
        uint32_t *p = buf.contents;
        // A full tile of maximum costs sums to 2^32. Two records fit.
        // Also check a partial second tile, and a count ending inside it.
        for (unsigned kind = 0; kind < 6; kind++) for (unsigned large = 0; large <= 1; large++) {
            memset(p, 0, buf.length);
            unsigned words = (unsigned)clamp_record_bytes(kind) / 4;
            assert(words == (kind < 2 ? 5 : kind < 4 ? 3 : 8));
            unsigned records = large ? 64 : 77;
            p[1] = large ? 64 : 69;
            struct clamp_job *job = (void *)(p + 4);
            *job = (struct clamp_job){ .in_gpu = buf.gpuAddress + 256, .count_gpu = buf.gpuAddress + 4,
                .out_off = 4096, .kind = kind, .stride = 20, .records = records, .counted = 1,
                .widest = 1u << 20, .vertices = 3 };
            for (unsigned i = 0; i < records; i++) {
                uint32_t *a = p + 64 + 5*i;
                a[0] = large ? (kind == 2 ? 1u << 20 : 1u << 24) : i + 1;
                a[1] = large && kind != 2 ? 4 : 1;
                a[2] = 1;
            }
            uint32_t *out = p + 1024;
            memset(out, 0xff, (records * words + 1) * 4);
            id<MTLCommandBuffer> cb = [queue commandBuffer];
            id<MTLComputeCommandEncoder> c = [cb computeCommandEncoder];
            [c setComputePipelineState:pipe];
            for (unsigned i = 0; i < 3; i++) [c setBuffer:buf offset:i ? 0 : 16 atIndex:i];
            [c dispatchThreadgroups:MTLSizeMake(1,1,1) threadsPerThreadgroup:MTLSizeMake(64,1,1)];
            [c endEncoding]; [cb commit]; [cb waitUntilCompleted];
            assert(cb.status == MTLCommandBufferStatusCompleted);
            assert(out[records * words] == UINT32_MAX);
            unsigned accepted = large ? (kind == 3 ? 16 : 2) : 69;
            for (unsigned i = 0; i < records; i++) {
                uint32_t *r = out + i * words;
                assert(r[0] == (i >= accepted ? 0 : !large ? i+1 :
                    kind == 3 ? 65535u : kind == 2 ? 1u << 20 : 1u << 24));
                if (kind >= 4) assert((r[5] != 0) == (i < accepted));
                if (i >= p[1]) for (unsigned j = 0; j < words; j++) assert(!r[j]);
            }
            if (large) assert(p[0] == (kind == 3 ? 16u * 65535 * 128 : 1u << 27));
        }

        // The plan, on a command stream: dispatches, a dispatch that writes
        // buffers and a texture barrier in one batch, up to the next barrier
        // that can order arguments. The garbage is only ever read back here.
        {
            id<MTLBuffer> args = [dev newBufferWithLength:4096 options:MTLResourceStorageModeShared];
            uint32_t *a = args.contents;
            static const uint32_t given[6][3] = {
                {UINT32_MAX, UINT32_MAX, UINT32_MAX}, {3, 4, 5}, {UINT32_MAX, 1, 1},
                {240, 135, 1}, {1u << 20, 2, 1}, {65535, 65535, 0} };
            static const uint32_t want[6][3] = {
                {0, 0, 0}, {3, 4, 5}, {65535, 1, 1}, {240, 135, 1}, {0, 0, 0}, {0, 0, 0} };
            memcpy(a, given, sizeof(given));
            #define H(op, len) ((op) | ((u64)(len) << 16))
            u64 w[256] = {0}, words = 0, at[8] = {0};
            for (int i = 0; i < 6; i++) {
                u64 *o = w + words;
                o[0] = H(K_INDIRECT, 17); o[1] = 2; o[2] = o_args(args);
                o[3] = 12u * (u64)i; o[4] = 12; o[5] = 1; o[8] = 1u << 20;
                words += 17;
                if (i == 1) { w[words] = H(K_DISPATCH, 12); words += 12; }
                if (i == 2) { w[words] = H(K_BARRIER, 1) | K_BARRIER_NO_IND; words += 1; }
                if (i == 4) { w[words] = H(K_BARRIER, 1); words += 1; }
            }
            memset(buf.contents, 0xff, buf.length);
            p[0] = 0;
            u64 used = 16, off = 0;
            assert(clamp_dispatches(w, words, 0, 0, at, buf, &used, &off) == 5);
            assert(off == 16 && at[4] && !at[5]);
            for (int i = 0; i < 5; i++) for (int j = 0; j < 3; j++) assert(!p[at[i] / 4 + j]);
            id<MTLCommandBuffer> cb = [queue commandBuffer];
            id<MTLComputeCommandEncoder> c = [cb computeCommandEncoder];
            [c setComputePipelineState:pipe];
            [c useResource:args usage:MTLResourceUsageRead];
            for (unsigned i = 0; i < 3; i++) [c setBuffer:buf offset:i ? 0 : off atIndex:i];
            [c dispatchThreadgroups:MTLSizeMake(5,1,1) threadsPerThreadgroup:MTLSizeMake(64,1,1)];
            [c endEncoding]; [cb commit]; [cb waitUntilCompleted];
            assert(cb.status == MTLCommandBufferStatusCompleted);
            for (int i = 0; i < 5; i++) for (int j = 0; j < 3; j++) assert(p[at[i] / 4 + j] == want[i][j]);
            assert(p[0] == 0);
            // The one behind the barrier is the next batch; nothing is checked twice.
            assert(clamp_dispatches(w, words, words - 17, 5, at, buf, &used, &off) == 1 && at[5]);
            assert(clamp_dispatches(w, words, 0, 0, at, buf, &used, &off) == 0);
            // With a count, the third one waits for what the second may write.
            memset(at, 0, sizeof(at));
            w[46 + 6] = o_args(args);
            assert(clamp_dispatches(w, words, 0, 0, at, buf, &used, &off) == 4 && !at[2]);
            assert(clamp_dispatches(w, words, 46, 2, at, buf, &used, &off) == 1 && at[2]);
        }
    }
}
SRC
} | xcrun clang -Wall -Wextra -Werror -fobjc-arc -framework Metal -framework Foundation -x objective-c - -o "$tmp/check"
"$tmp/check"
echo "metal clamp tests passed"
