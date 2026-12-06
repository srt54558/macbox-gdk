#![cfg(windows)]

use std::path::PathBuf;
use std::process::Command;

use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, EXCEPTION_BREAKPOINT};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH,
    EXCEPTION_POINTERS, RaiseException,
};

const TEST_LOG: &str = "MACBOX_TEST_CRASH_LOG";
const TEST_MEMORY_TRACE: &str = "MACBOX_TEST_MEMORY_TRACE";

#[test]
fn unhandled_access_violation_saves_memory_trace() {
    if let Some(log) = std::env::var_os(TEST_MEMORY_TRACE) {
        use gdk_core::memory_trace::{self, Kind};

        gdk_loader::log_crashes_to(PathBuf::from(log));
        gdk_loader::report_crashes();
        memory_trace::record(Kind::VirtualAllocated, 0x10000, 256, 0, 0);
        memory_trace::record(Kind::StorageVirtualWrite, 0x10000, 256, 0, 0);
        let parameters = [0, 0x10000];
        // SAFETY: this synthetic exception describes reading an address.
        // Windows copies the parameters and dispatches the exception.
        unsafe {
            RaiseException(EXCEPTION_ACCESS_VIOLATION as u32, 0, 2, parameters.as_ptr());
        }
        panic!("the access violation was handled");
    }

    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("crashes.log");
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "unhandled_access_violation_saves_memory_trace", "--nocapture"])
        .env(TEST_MEMORY_TRACE, &log)
        .env("MACBOX_MEMORY_TRACE", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("memory trace saved"), "{stderr}");
    let report = std::fs::read_to_string(&log).unwrap();
    assert!(report.contains("unhandled exception 0xc0000005"));

    let trace = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap())
        .find(|entry| entry.file_name().to_string_lossy().starts_with("memory-trace-"))
        .unwrap();
    let trace = std::fs::read_to_string(trace.path()).unwrap();
    assert!(trace.contains("register rsp address="));
    assert!(trace.contains("1 virtual-allocated address=0x10000 length=0x100"));
    assert!(trace.contains("2 storage-virtual-write address=0x10000 length=0x100"));
    assert!(trace.contains("memory trace virtual missing=0"));
    assert!(trace.contains("memory trace activity missing=0"));
}

#[test]
fn startup_defers_symbol_loading_on_wine() {
    use windows_sys::Win32::System::Diagnostics::Debug::{SYMOPT_DEFERRED_LOADS, SymGetOptions};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

    // SAFETY: ntdll is loaded in the current process and the names are NUL-terminated.
    let (wine, before) = unsafe {
        let ntdll = GetModuleHandleA(c"ntdll.dll".as_ptr().cast());
        assert!(!ntdll.is_null());
        (
            GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_some(),
            SymGetOptions(),
        )
    };
    gdk_loader::report_crashes();
    let expected = before | if wine { SYMOPT_DEFERRED_LOADS } else { 0 };
    // SAFETY: DbgHelp's options getter takes no arguments.
    assert_eq!(unsafe { SymGetOptions() }, expected);
}

#[test]
fn first_chance_breakpoint_logging() {
    if let Some(log) = std::env::var_os(TEST_LOG) {
        gdk_loader::log_crashes_to(PathBuf::from(log));
        gdk_loader::note_title_output("synthetic title output");
        gdk_loader::report_crashes();

        unsafe extern "system" fn handle_breakpoint(info: *mut EXCEPTION_POINTERS) -> i32 {
            // SAFETY: the system passes valid exception pointers.
            if unsafe { (*(*info).ExceptionRecord).ExceptionCode } == EXCEPTION_BREAKPOINT {
                EXCEPTION_CONTINUE_EXECUTION
            } else {
                EXCEPTION_CONTINUE_SEARCH
            }
        }

        // SAFETY: register after MacBox's vectored handler. This synthetic
        // breakpoint is continuable and the handler needs no extra data.
        unsafe {
            assert!(!AddVectoredExceptionHandler(0, Some(handle_breakpoint)).is_null());
            RaiseException(EXCEPTION_BREAKPOINT as u32, 0, 0, std::ptr::null());
        }
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    for opt_in in [false, true] {
        let log = dir.path().join(format!("breakpoint-{opt_in}.log"));
        let mut child = Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", "first_chance_breakpoint_logging", "--nocapture"])
            .env(TEST_LOG, &log)
            .env_remove("MACBOX_CRASH_BREAKPOINTS");
        if opt_in {
            child.env("MACBOX_CRASH_BREAKPOINTS", "1");
        }
        let output = child.output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{}\n{stderr}", output.status);
        assert!(stderr.contains("first-chance exception 0x80000003"));

        if cfg!(feature = "diagnostics") && opt_in {
            let report = std::fs::read_to_string(&log).unwrap();
            assert!(report.contains("first-chance exception 0x80000003 at "));
            assert!(report.contains("  #0 "));
            assert!(report.contains("  title said: synthetic title output"));
            assert!(!report.contains("unhandled exception"));
        } else {
            assert!(!log.exists());
        }
    }
}
