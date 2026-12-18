# GPU lifecycle: one way to start, one way in, one way out

The code is in `tools/macos/metal-bridge*.sh`: `init` is the start, `gate_enter` and `gate_leave` are the gate, `commit_tracked` and `commit_tracked4` commit, and `stop_gpu` is the stop. Update this page when they change.

## The rule

1. The GPU is set up by one function, completely or not at all.
2. All GPU work goes through one gate, whatever sends it: drawing, compute, ray tracing, upscaling, frame generation or display.
3. Every stop goes through one function, whatever asked for it: a quit, a closed window, a signal, a crash or the title's own exit.
4. The GPU is always shut down properly, whatever state the title is in. A title that does not answer, has crashed or refuses to suspend cannot skip or cut short the GPU's shutdown.
5. Nothing MacBox does may leave the GPU in a state that only a restart clears. Two things follow: never send the GPU a job that may not finish, and never exit while the GPU still has our work.

A new feature that sends GPU work uses the gate. A new way to end the process calls the stop function. Neither gets its own copy of these steps.

Watch for Apple frameworks that commit by themselves. MetalFX, which MacBox uses, only encodes into a command buffer that MacBox commits. MPSGraph, which it does not use, [may commit the command buffer it is given](https://developer.apple.com/documentation/metalperformanceshadersgraph/mpsgraph/encode(to:feeds:targetoperations:resultsdictionary:executiondescriptor:)), which would go around the gate.

## Why

If a process exits while the GPU still runs its work, it can stay behind as an unkillable process (state `E`) that holds the GPU until a restart (#291). To exit safely, MacBox has to know that no new work can start and that all earlier work has finished.

## What Metal guarantees

| Apple's documentation | What it means here |
|---|---|
| Once a command buffer is committed, "the only valid operations are to wait for the command buffer to be scheduled or completed" and to check its status ([Metal Programming Guide](https://developer.apple.com/library/archive/documentation/Miscellaneous/Conceptual/MetalProgrammingGuide/Cmd-Submiss/Cmd-Submiss.html), archived, 2016). Neither the current Metal documentation nor the macOS 27.3 SDK headers have a cancel method for GPU work, Metal 4 included. The only one, [`tryCancel()`](https://developer.apple.com/documentation/metal/mtliocommandbuffer/trycancel()) on `MTLIOCommandBuffer`, is for loading files. | A stop can only refuse new work and wait for the rest. |
| A command buffer's status only moves forward, and ends at [`completed` or `error`](https://developer.apple.com/documentation/metal/mtlcommandbuffer/status). | Work that fails still counts as finished. Apple does not say that failed work still signals its events, so the completion handler has to release them. |
| [Completion handlers](https://developer.apple.com/documentation/metal/mtlcommandbuffer/addcompletedhandler(_:)) must be added before `commit()`. | Counting belongs in the one function that commits. |
| [`waitUntilCompleted()`](https://developer.apple.com/documentation/metal/mtlcommandbuffer/waituntilcompleted()) also waits for the completion handlers, and the archived guide says that handlers should finish quickly and leave blocking work to another thread. | Never run the stop inside a completion handler: it could wait for itself. Hand it to another thread. |
| Metal 4 command buffers have no status and no completion handlers. A [feedback handler](https://developer.apple.com/documentation/metal/mtl4commitoptions/addfeedbackhandler(_:)), passed along with the commit, reports the end of the work and any error. [Signals](https://developer.apple.com/documentation/metal/mtl4commandqueue/signalevent(_:value:)) and [waits](https://developer.apple.com/documentation/metal/mtl4commandqueue/waitforevent(_:value:)) are separate operations on the queue. | With Metal 4, one function has to do the waits, the commit and the signals together. Apple does not say that feedback comes after a later signal, so also wait for the last signalled values. |
| [Creating a command buffer](https://developer.apple.com/documentation/metal/mtlcommandqueue/makecommandbuffer()) blocks while the queue has no free one, until the GPU finishes one. The limit is 64 unless the queue sets another; the bridge sets 256 for drawing and 128 for compute. | A thread inside the gate may be waiting for the GPU. |
| [Waits for an event can time out](https://developer.apple.com/documentation/metal/mtlevent). On an `MTLCommandQueue` that terminates the waiting command buffer. On an `MTL4CommandQueue` the work after the wait runs anyway. | Refused work must not leave committed work waiting for its signal. With Metal 4, a missed signal lets later work run before the data it needs is ready, so it may read garbage. |
| Setting a shared event's [`signaledValue`](https://developer.apple.com/documentation/metal/mtlsharedevent/signaledvalue) lets every command waiting for that value or a lower one run. | The CPU can release those waits. This works for an `MTLSharedEvent`, not a plain `MTLEvent`. By default, drawing is ordered by a plain one (`queue_order_fast`), which only other GPU work can signal. |
| [`endResidency()`](https://developer.apple.com/documentation/metal/mtlresidencyset/endresidency()) says the allocations no longer need to be resident and their memory can be reused. Apple does not say that it waits for running work. | Only call it once the GPU is idle. |
| Command buffers made [without retained references](https://developer.apple.com/documentation/metal/mtlcommandqueue/makecommandbufferwithunretainedreferences()), and [all Metal 4 command buffers](https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api), do not keep their resources alive. Releasing one too early "may trigger a runtime error or erratic behavior". | Free buffers, textures and heaps only once the GPU is idle. |
| [`nextDrawable()`](https://developer.apple.com/documentation/quartzcore/cametallayer/nextdrawable()) waits up to one second by default. | Get the drawable before entering the gate, so a stop never waits for the display. |

Apple's guide to [moving an app to the background](https://developer.apple.com/documentation/metal/preparing-your-metal-app-to-run-in-the-background) uses the same order: stop the code that commits new command buffers, then deal with the work already committed. It is written for iOS and tvOS and only waits until work is *scheduled*. An exit also frees the memory, so it has to wait until work is *completed*.

Metal does [stop work](https://developer.apple.com/documentation/metal/mtlcommandbuffererror-swift.struct/timeout) that takes "more time to run than the system allows" or waits too long for an event. Apple gives no number for either, and #291 shows that a process can still get stuck. Do not rely on it. After too many timeouts or hangs, macOS [revokes the process's GPU access](https://developer.apple.com/documentation/metal/mtlcommandbuffererror-swift.struct/accessrevoked).

## Metal 3 and Metal 4

[metal-support.md](metal-support.md) lists which part uses which, and what each needs. The goal is Metal 4 wherever it is available, but that is later work. This design only makes sure that whatever MacBox uses the GPU for starts and stops properly, on either one.

With `MACBOX_METAL4_CMD=1`, one frame uses queues of both kinds, and they wait for each other's events. So there is one gate, one count and one stop for both, not one for each:

- The function that commits has a Metal 3 and a Metal 4 form. Both check the same flag and use the same count.
- A completion handler ends the count for Metal 3, a feedback handler for Metal 4.
- In place of Metal's limit on command buffers, the Metal 4 path has its own 32 slots per queue. A thread inside the gate can wait for one of those as well.
- A missed signal stops the waiting work on a Metal 3 queue, but lets it run on a Metal 4 queue. The stop therefore releases a wait only once nothing can commit any more, and treats the results of that work as garbage.

## Every job must finish

Committed work cannot be cancelled, so a job has to be safe before it is sent.

| Cause of an endless job | Protection |
|---|---|
| Garbage group counts in an indirect dispatch or draw | Every indirect job reads its counts from a checked copy that the title cannot change afterwards. A dispatch of more than 2^20 groups runs nothing. The copy starts out as zeros, so a job whose check did not run does nothing either. |
| A loop in a translated shader that never ends | A loop stops after 2^14 iterations for each entry. Nested loops multiply, so all loops of a nest together also stop after 2^16. |
| A wait for an event that nobody signals | Refused or failed work releases its waits (see the gate). |

One pass on the GPU checks every indirect dispatch up to the next barrier that can order indirect arguments, because no work may change them before that. A dispatch with a count or several records is checked later if an earlier dispatch of the same batch may have written them. The pass needs a barrier before it and a new encoder after it: about 5 µs for each batch on the Mac it was measured on. Checking the counts on the CPU while encoding is not enough, because the GPU can write them later.

## The start

One function sets up the GPU, the first time the backend is needed:

1. Claim it. Other callers wait for the result. If a stop has already been asked for, refuse.
2. Make the device and check what this Mac supports.
3. Make everything the chosen settings need, on Metal 3 and Metal 4: queues, events, residency sets, and the present worker if frame generation is on. Nothing makes a queue later. Features that are off get nothing.
4. Open the gate. No GPU work can be sent before this.

If a step fails, release what was made, with the same release step that the stop uses, and report why. If only Metal 4 fails, carry on with Metal 3.

A stop that arrives during the start waits for it to finish or fail, and then runs as usual. After a stop, the GPU cannot be set up again.

## The gate

The gate is a closed flag and a count of threads inside. It is not a lock: different threads can be inside at the same time, and the existing locks still decide the order of work.

**Sending work**

1. Enter before taking a submit lock and before reserving a serial or an event value. Entering adds to the count, then checks the flag. If the gate is closed, take the count back and report a refusal.
2. Encode, then commit through the one function that counts command buffers. That function also refuses everything once step 5 of the stop has begun, so a thread that was stuck inside the gate cannot commit late. The only exception is the stop's own release of `queue_order_fast`. With Metal 4, the function also does the event waits and signals on the queue, and a refusal does none of them.
3. Leave, on every path out, including errors.

**When work is refused**

- Do not reserve a serial or event value for it. If one is already reserved, release whatever waits for it.
- Do not tell the title the work is done while earlier work is still running, because the title may then reuse memory the GPU is reading. Hold the answer until the GPU is idle.

**Closing**

1. Set the flag.
2. Wait for the count of threads inside to reach zero. Do not hold a submit lock here, because a thread inside may need it to leave.
3. Wait for the count of command buffers in flight to reach zero.

The flag and the count use sequentially consistent atomics, so a thread either sees the closed gate or is seen by the stop. Once closed, the gate stays closed.

## The stop

| Step | What happens | Limit |
|---|---|---|
| 1. Claim | The first caller runs the stop. Later callers wait for it to finish. | The whole stop |
| 2. Suspend the title | Run its constrained and suspend routines. The gate is still open, because they may send and wait for GPU work. The stop goes on at the limit whether or not they have finished. | 1 s |
| 3. Save the pipeline cache | Before the GPU is released. Skipped after a crash. | Short |
| 4. Close the gate | As above. Waits still report the real state of the GPU. | 5 s after the last thread left |
| 5. Wait for the GPU | All committed command buffers complete. | None |
| 6. Release | Report the GPU as stopped, signal the shared events, end residency and free the heaps. | Short |
| 7. End the process | Exit with the right code for the source. | Short |

Step 4 has a limit because a crashed or ended thread may never leave the gate, and because a thread inside may be waiting for a free command buffer while the GPU is stuck.

Step 5 has none: the process does not exit while the GPU has its work. If no command buffer completes for 5 s, the stop logs the oldest one, says that the GPU is still busy and looks for waits that nobody will signal. It releases an event only if every value that committed work will signal has already been signalled. Releasing one earlier would let healthy work run before the work it depends on. The CPU cannot signal `queue_order_fast`, so one command buffer on `order_recovery_queue` does. It is counted like any other, so the stop waits for it too. Then it keeps waiting. Never end residency or free heaps under running work.

`tools/macos/run.sh`, `play-bench.sh` and `profile-harness.sh` wait for the process as well, and say so. They never kill it while it is stopping. A relaunched title waits until the old process is gone.

A signal goes through the runtime, which suspends the title and then asks for the stop. If it has not done so after 5 s, the bridge stops the GPU by itself and ends the process.

### What each source does

| Source | Suspends the title | Waits for the GPU |
|---|---|---|
| Quit, closed window, relaunch | Yes | Yes |
| SIGTERM, SIGINT, SIGHUP, console control events | Yes | Yes |
| The title's own exit, or its main thread returning | No, it is already ending | Yes |
| Crash, abort, unimplemented import, host GPU failure | No, its threads may be broken | Yes |
| macOS revokes GPU access | No | Yes. Apple does not say that work already committed has ended by then |

A crashed or ended thread may never release a lock either, so every wait for a lock has a limit.

## What is outside our control

If a job still hangs the GPU, waiting does not free it. Only macOS can abort the job, and #291 and #311 have cases where it did not. Treat every hang as a bug in MacBox: find the job and close that cause under "Every job must finish".

A process that is killed outright (SIGKILL, which is what `kill -9` sends) gets no chance to run any of this. MacBox's own scripts and launcher must never do that to a process that is still stopping.

## Tests

They are in `crates/gdk-gpu/src/metal/tests/lifecycle.rs`, each in a process of its own. Run them with `MACBOX_METAL4_CMD` off and on. `tools/macos/tests/metal-clamp.sh` checks the group counts by reading the checked copy back on the CPU; run it before a change to that check sends anything to the GPU.

- A stop before the first use of the GPU: a later use is refused, and no device is made.
- A stop during the start: the GPU is released, and no work is sent.
- A start that fails at each step: everything made until then is released.
- A Mac or macOS without Metal 4, and a Metal 4 set-up that fails: MacBox runs on Metal 3, and the stop works the same.
- A stop during drawing, ray tracing builds and frame generation: no command buffer is committed after the gate closes, and none is in flight when residency ends.
- A thread paused inside the gate just before its commit: the stop waits for it.
- A thread inside the gate waiting for a free command buffer: the stop finishes once the GPU catches up.
- Drawing that waits for a value of `queue_order_fast` that nobody signals: the stop releases it and finishes.
- Metal 4 work refused at the commit: none of its events are signalled on the queue.
- A stop asked for from a completion handler: it runs on another thread and finishes.
- A present worker waiting for a drawable: the stop does not wait for it, and it commits nothing afterwards.
- Refused work that other work waits for: the stop finishes without running into its limit.
- Two stops at once: neither returns before the GPU is released.
- A signal runs the title's suspend routines before the gate closes.
- A title whose suspend routine never returns: the GPU is still drained and released.
- GPU work that takes longer than 5 s: the stop waits for all of it.
- Indirect dispatches with group counts of 0xFFFFFFFF, both already there at encode time and written just before the GPU reads them: the job finishes.
- Nested loops that never end on their own: the job finishes (in `gdk-shader`, on the CPU).
- A source check that fails if the bridge commits GPU work outside the one function.
- Frame time with and without the gate, to confirm that it costs nothing measurable.
