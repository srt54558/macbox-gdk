//! The GPU's one start, gate and stop (docs/gpu-lifecycle.md). Each case runs
//! in a process of its own, because a stop is final.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::super::bridge::{self, LifeArgs, RtGeomDesc};
use super::super::*;

const STARTING: u64 = 1;
const RUNNING: u64 = 2;
const FAILED: u64 = 3;
const STOPPED: u64 = 4;

/// The bridge's test operations (`lifecycle`).
const PAUSE_NEXT_COMMIT: u64 = 16;
const ORPHAN_WAIT: u64 = 17;
const STOP_IN_HANDLER: u64 = 18;
const PRESENT_JOB: u64 = 19;
const RAISE: u64 = 20;
const LOSE_GPU: u64 = 21;

fn life() -> LifeArgs {
    bridge::loaded().expect("the bridge is loaded").life(0, 0)
}

fn op(op: u64, value: u64) {
    let a = bridge::loaded().expect("the bridge is loaded").life(op, value);
    assert_eq!(a.ok, 1, "test operation {op}");
}

/// Runs `child` as test `name` in a new process with `vars`; its exit code and
/// output. In that process, runs it and returns `None`.
fn in_child(name: &str, vars: &[(&str, &str)], child: impl FnOnce()) -> Option<(Option<i32>, String)> {
    const CHILD: &str = "MACBOX_TEST_LIFECYCLE_CHILD";
    if std::env::var(CHILD).as_deref() == Ok(name) {
        child();
        println!("child finished");
        return None;
    }
    super::bridge(name)?;
    let started = Instant::now();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("metal::tests::lifecycle::{name}"), "--nocapture", "--test-threads=1"])
        .env(CHILD, name)
        .envs(vars.iter().copied())
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    // The bridge's own lines go straight to the host's stderr.
    println!("{name} {vars:?}: {:?} after {:.1} s", out.status.code(), started.elapsed().as_secs_f32());
    for line in text.lines().filter(|l| l.contains("the stop")) {
        println!("  {line}");
    }
    Some((out.status.code(), text))
}

/// [`in_child`], which has to finish without a failure.
fn child_passes(name: &str, vars: &[(&str, &str)], child: impl FnOnce()) {
    if let Some((code, text)) = in_child(name, vars, child) {
        assert!(code == Some(0) && text.contains("child finished"), "{name} {vars:?}: exit code {code:?}\n{text}");
    }
}

/// The stop is over: the GPU is idle, nothing holds residency, and nothing is
/// committed any more.
fn assert_stopped() -> LifeArgs {
    let a = life();
    assert_eq!((a.state, a.closed, a.inflight, a.residency_ended), (STOPPED, 1, 0, 1), "{a:?}");
    a
}

/// A command buffer that fills `buf` `passes` times.
fn fills(m: &Metal, buf: &SharedBuffer, len: usize, passes: u32) -> u64 {
    let mut s = Stream::default();
    for pass in 0..passes {
        s.fill(buf.handle, 0, len as u64, pass as u8);
    }
    m.submit(&mut s).expect("submit")
}

#[test]
fn a_stop_before_the_start_refuses_it() {
    child_passes("a_stop_before_the_start_refuses_it", &[], || {
        crate::shutdown();
        assert!(metal().is_none());
        assert!(bridge::loaded().is_none(), "nothing was set up");
    });
}

#[test]
fn a_stop_with_the_bridge_loaded_refuses_a_start() {
    child_passes("a_stop_with_the_bridge_loaded_refuses_a_start", &[], || {
        Bridge::load().expect("bridge");
        crate::shutdown();
        assert!(metal().is_none());
        let a = life();
        assert_eq!((a.state, a.objects, a.committed), (STOPPED, 0, 0), "{a:?}");
    });
}

#[test]
fn a_stop_during_the_start_releases_the_gpu() {
    child_passes("a_stop_during_the_start_releases_the_gpu", &[], || {
        Bridge::load().expect("bridge");
        let starter = std::thread::spawn(|| metal().is_some());
        while life().state < STARTING {
            std::hint::spin_loop();
        }
        let at_stop = life().state;
        crate::shutdown();
        let a = assert_stopped();
        assert_eq!((a.committed, a.refused), (0, 0), "{a:?}");
        println!("state at the stop {at_stop}; the start succeeded: {}", starter.join().unwrap());
    });
}

/// Every step of the start before Metal 4's, which is the last.
const STEPS: u64 = 9;

#[test]
fn a_start_that_fails_releases_what_it_made() {
    const NAME: &str = "a_start_that_fails_releases_what_it_made";
    for step in 1..=STEPS {
        child_passes(NAME, &[("MACBOX_TEST_START_FAIL_STEP", &step.to_string())], || {
            assert!(metal().is_none());
            let a = life();
            assert_eq!((a.state, a.objects, a.committed, a.closed), (FAILED, 0, 0, 1), "{a:?}");
            crate::shutdown();
            assert_eq!(life().state, STOPPED);
        });
        if std::env::var_os("MACBOX_TEST_LIFECYCLE_CHILD").is_some() {
            return;
        }
    }
}

/// With Metal 4 chosen this is a Metal 4 set-up that fails; else the same as a
/// Mac without it.
#[test]
fn metal_3_takes_over_when_metal_4_does_not_start() {
    const NAME: &str = "metal_3_takes_over_when_metal_4_does_not_start";
    child_passes(NAME, &[("MACBOX_TEST_START_FAIL_STEP", &(STEPS + 1).to_string())], || {
        let m = metal().expect("Metal 3");
        assert_eq!((life().state, life().metal4), (RUNNING, 0));
        let buf = m.new_buffer(4096).expect("buffer");
        let serial = fills(m, &buf, 4096, 7);
        assert!(m.wait(serial, Duration::from_secs(5)) >= serial);
        // SAFETY: a shared buffer of 4096 bytes the GPU has finished with.
        assert_eq!(unsafe { std::ptr::read_volatile(buf.cpu as *const u8) }, 6);
        crate::shutdown();
        assert_stopped();
    });
}

/// Drawing, ray tracing builds and the present worker from several threads
/// when the stop comes.
#[test]
fn nothing_is_committed_once_the_gate_has_closed() {
    child_passes("nothing_is_committed_once_the_gate_has_closed", &[], || {
        static OVER: AtomicBool = AtomicBool::new(false);
        static SENT: AtomicU64 = AtomicU64::new(0);
        let m = metal().expect("Metal");
        let mut threads = Vec::new();
        for _ in 0..3 {
            threads.push(std::thread::spawn(move || {
                let buf = m.new_buffer(1 << 20).expect("buffer");
                while !OVER.load(Ordering::SeqCst) {
                    let serial = fills(m, &buf, 1 << 20, 4);
                    SENT.fetch_add(1, Ordering::SeqCst);
                    assert!(m.wait(serial, Duration::from_secs(30)) >= serial);
                }
            }));
        }
        threads.push(std::thread::spawn(move || {
            let vbuf = m.new_buffer(36).expect("buffer");
            let corners: [f32; 9] = [-1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 0.0, 1.0, 1.0];
            // SAFETY: a shared buffer of 36 bytes nobody else uses.
            unsafe { std::ptr::copy_nonoverlapping(corners.as_ptr().cast::<u8>(), vbuf.cpu as *mut u8, 36) };
            let geom = triangle(vbuf.handle);
            while !OVER.load(Ordering::SeqCst) {
                let _ = m.rt_build_blas(&[geom], false, false);
            }
        }));
        threads.push(std::thread::spawn(move || {
            while !OVER.load(Ordering::SeqCst) {
                // Refused once the stop has begun.
                let _ = m.life(PRESENT_JOB, 0);
                std::thread::sleep(Duration::from_millis(1));
            }
        }));
        std::thread::sleep(Duration::from_millis(300));
        crate::shutdown();
        let after = assert_stopped();
        std::thread::sleep(Duration::from_millis(300));
        let later = life();
        assert_eq!((later.committed, later.inflight), (after.committed, 0), "{later:?}");
        OVER.store(true, Ordering::SeqCst);
        threads.into_iter().for_each(|t| t.join().unwrap());
        assert_eq!(life().committed, after.committed);
        assert!(SENT.load(Ordering::SeqCst) > 3 && after.committed > 10, "{after:?}");
    });
}

fn triangle(vertices: u64) -> RtGeomDesc {
    RtGeomDesc { vertex_buf: vertices, vertex_stride: 12, vertex_count: 3, opaque: 1, ..Default::default() }
}

/// Waits until a thread is inside the gate.
fn one_inside() {
    let began = Instant::now();
    while life().inside == 0 {
        assert!(began.elapsed() < Duration::from_secs(5), "no thread entered the gate");
        std::thread::yield_now();
    }
    std::thread::sleep(Duration::from_millis(50));
}

#[test]
fn the_stop_waits_for_a_thread_inside_the_gate() {
    child_passes("the_stop_waits_for_a_thread_inside_the_gate", &[], || {
        let m = metal().expect("Metal");
        let buf = m.new_buffer(4096).expect("buffer");
        let cpu = buf.cpu;
        let before = life().committed;
        op(PAUSE_NEXT_COMMIT, 1500);
        let began = Instant::now();
        let sender = std::thread::spawn(move || fills(m, &buf, 4096, 10));
        one_inside();
        crate::shutdown();
        assert!(began.elapsed() >= Duration::from_millis(1500), "the stop did not wait: {:?}", began.elapsed());
        let a = assert_stopped();
        assert_eq!((a.committed, a.refused), (before + 1, 0), "{a:?}");
        // SAFETY: a shared buffer of 4096 bytes the GPU has finished with.
        assert_eq!(unsafe { std::ptr::read_volatile(cpu as *const u8) }, 9, "its work was done");
        sender.join().unwrap();
    });
}

/// A thread that stays inside the gate past the limit, as a crashed one does.
/// Its work is refused as a whole, and it gets its answer after the stop.
#[test]
fn a_commit_after_the_gate_was_given_up_is_refused() {
    child_passes("a_commit_after_the_gate_was_given_up_is_refused", &[], || {
        let m = metal().expect("Metal");
        let buf = m.new_buffer(4096).expect("buffer");
        let cpu = buf.cpu;
        let before = life().committed;
        op(PAUSE_NEXT_COMMIT, 7000);
        let sender = std::thread::spawn(move || {
            let serial = fills(m, &buf, 4096, 10);
            (serial, m.wait(serial, Duration::from_secs(1)), life().state)
        });
        one_inside();
        crate::shutdown();
        assert_stopped();
        let (serial, done, state) = sender.join().unwrap();
        let a = life();
        assert!(done >= serial && state == STOPPED, "{serial} {done} {state}");
        assert_eq!((a.committed, a.refused, a.inflight, a.inside), (before, 1, 0, 0), "{a:?}");
        // SAFETY: a shared buffer of 4096 bytes no GPU work touched.
        assert_eq!(unsafe { std::ptr::read_volatile(cpu as *const u8) }, 0, "refused work ran");
    });
}

/// More command buffers than a queue takes (256 on Metal 3, 32 slots on Metal
/// 4), and more than 5 s of work: the sender waits inside the gate for the GPU,
/// and the stop waits for all of it.
#[test]
fn the_stop_waits_for_all_work_however_long() {
    child_passes("the_stop_waits_for_all_work_however_long", &[], || {
        const LEN: usize = 256 << 20;
        let m = metal().expect("Metal");
        let buf = m.new_buffer(LEN).expect("buffer");
        // How long one pass takes here once the buffer's pages are in, so a
        // full queue is about 8 s of work.
        let mut pass = 0.0;
        for _ in 0..2 {
            let began = Instant::now();
            let serial = fills(m, &buf, LEN, 100);
            assert!(m.wait(serial, Duration::from_secs(30)) >= serial);
            pass = began.elapsed().as_secs_f64() / 100.0;
        }
        let in_flight = if life().metal4 == 1 { 32.0 } else { 256.0 };
        let passes = (8.0 / in_flight / pass).clamp(1.0, 2000.0) as u32;
        let sender = std::thread::spawn(move || {
            for _ in 0..in_flight as u32 + 20 {
                fills(m, &buf, LEN, passes);
            }
        });
        std::thread::sleep(Duration::from_millis(500));
        let (at_stop, began) = (life(), Instant::now());
        crate::shutdown();
        println!("at the stop {at_stop:?}; it took {:?}, {passes} passes each", began.elapsed());
        assert_stopped();
        assert!(at_stop.inflight >= 16 && at_stop.inside == 1, "{at_stop:?}");
        assert!(began.elapsed() > Duration::from_secs(5), "too little work: {:?}", began.elapsed());
        sender.join().unwrap();
    });
}

/// A command buffer waits for an order value that nothing signals. The stop
/// releases it. Two threads ask for the stop; neither returns before its end.
#[test]
fn an_orphaned_wait_is_released_and_every_caller_waits() {
    child_passes("an_orphaned_wait_is_released_and_every_caller_waits", &[], || {
        metal().expect("Metal");
        op(ORPHAN_WAIT, 0);
        let began = Instant::now();
        let callers = [0, 1].map(|_| {
            std::thread::spawn(|| {
                crate::shutdown();
                assert_stopped();
            })
        });
        callers.into_iter().for_each(|t| t.join().unwrap());
        assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
    });
}

#[test]
fn a_stop_from_a_completion_handler_finishes() {
    child_passes("a_stop_from_a_completion_handler_finishes", &[], || {
        metal().expect("Metal");
        op(STOP_IN_HANDLER, 0);
        let began = Instant::now();
        while life().state != STOPPED {
            assert!(began.elapsed() < Duration::from_secs(4), "{:?}", life());
            std::thread::sleep(Duration::from_millis(5));
        }
        crate::shutdown();
        assert_stopped();
    });
}

/// The present worker still waits for a drawable, and `queue` waits for the
/// frame slot that its job frees.
#[test]
fn the_stop_does_not_wait_for_a_drawable() {
    child_passes("the_stop_does_not_wait_for_a_drawable", &[], || {
        metal().expect("Metal");
        op(PRESENT_JOB, 1);
        let began = Instant::now();
        crate::shutdown();
        assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
        assert_stopped();
    });
}

/// What the runtime does on a signal: here the title's suspend still reaches
/// the GPU, because the gate is open.
#[test]
fn a_signal_suspends_the_title_before_the_gate_closes() {
    let ran = in_child("a_signal_suspends_the_title_before_the_gate_closes", &[], || {
        crate::on_end_request(|request| {
            let m = metal().expect("Metal");
            assert_eq!(life().closed, 0, "the gate closed before the title was suspended");
            let buf = m.new_buffer(4096).expect("buffer");
            let serial = fills(m, &buf, 4096, 3);
            assert!(m.wait(serial, Duration::from_secs(5)) >= serial);
            println!("suspended after {request:?}");
            crate::shutdown();
            assert_stopped();
            println!("stopped");
            std::process::exit(43);
        });
        metal().expect("Metal");
        op(RAISE, 15);
        std::thread::sleep(Duration::from_secs(30));
    });
    if let Some((code, text)) = ran {
        assert!(text.contains("suspended after Signal(15)") && text.contains("stopped\n"), "{text}");
        assert_eq!(code, Some(43), "{text}");
    }
}

/// Nobody suspends the title, or the title never answers: the GPU is stopped
/// all the same, and the process ends.
#[test]
fn a_signal_stops_the_gpu_without_an_answer() {
    const NAME: &str = "a_signal_stops_the_gpu_without_an_answer";
    for hang in ["0", "1"] {
        let ran = in_child(NAME, &[("MACBOX_TEST_HANG", hang)], || {
            if std::env::var("MACBOX_TEST_HANG").as_deref() == Ok("1") {
                crate::on_end_request(|_| {
                    loop {
                        std::thread::park();
                    }
                });
            }
            let m = metal().expect("Metal");
            let buf = m.new_buffer(1 << 20).expect("buffer");
            fills(m, &buf, 1 << 20, 100);
            op(RAISE, 15);
            std::thread::sleep(Duration::from_secs(60));
        });
        let Some((code, text)) = ran else { return };
        assert!(code != Some(0) && !text.contains("child finished"), "{code:?}\n{text}");
    }
}

#[test]
fn a_lost_gpu_is_stopped_and_reported() {
    let ran = in_child("a_lost_gpu_is_stopped_and_reported", &[], || {
        crate::on_end_request(|request| {
            crate::shutdown();
            assert_stopped();
            println!("ended by {request:?}");
            std::process::exit(44);
        });
        metal().expect("Metal");
        op(LOSE_GPU, 0);
        std::thread::sleep(Duration::from_secs(30));
    });
    if let Some((code, text)) = ran {
        assert!(code == Some(44) && text.contains("ended by GpuLost"), "{code:?}\n{text}");
    }
}
