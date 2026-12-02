use serde::{Deserialize, Serialize};

/// High-precision backend cold-startup phase timings recorded during Tauri `setup()`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupMetrics {
    pub db_init_ms: u64,
    pub http_init_ms: u64,
    pub secret_store_init_ms: u64,
    pub total_backend_init_ms: u64,
}

/// Live OS-level memory counters for the Rust host process (`rustapi.exe`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessMemoryMetrics {
    pub working_set_bytes: u64,
    pub private_bytes: u64,
    pub peak_working_set_bytes: u64,
}

/// Snapshot of runtime performance and resource health exposed via `get_runtime_diagnostics`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDiagnostics {
    pub startup: StartupMetrics,
    pub memory: ProcessMemoryMetrics,
    pub active_ws_sessions: usize,
    pub cached_http_clients: usize,
    pub active_http_requests: usize,
}

/// Samples current process memory usage via Win32 `K32GetProcessMemoryInfo` on Windows
/// or Darwin `proc_pidinfo` / `getrusage` on macOS.
pub fn sample_process_memory() -> ProcessMemoryMetrics {
    #[cfg(windows)]
    {
        use std::mem::{size_of, zeroed};
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;

        // SAFETY: `PROCESS_MEMORY_COUNTERS_EX` is a standard Win32 POD struct whose first fields
        // match `PROCESS_MEMORY_COUNTERS`, and `cb` is set to the exact size of the `_EX` struct
        // as documented by Microsoft Learn for `K32GetProcessMemoryInfo`.
        unsafe {
            let mut counters: PROCESS_MEMORY_COUNTERS_EX = zeroed();
            counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            let ok = K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX)
                    .cast::<PROCESS_MEMORY_COUNTERS>(),
                counters.cb,
            );
            if ok != 0 {
                return ProcessMemoryMetrics {
                    working_set_bytes: counters.WorkingSetSize as u64,
                    private_bytes: counters.PrivateUsage as u64,
                    peak_working_set_bytes: counters.PeakWorkingSetSize as u64,
                };
            }
        }
        ProcessMemoryMetrics::default()
    }

    #[cfg(target_os = "macos")]
    {
        use std::mem::{size_of, zeroed};

        // SAFETY: `proc_taskinfo` and `rusage` are plain C structs initialized to zero;
        // buffer size matches the exact struct size passed to Darwin `proc_pidinfo` and `getrusage`.
        unsafe {
            let mut task_info: libc::proc_taskinfo = zeroed();
            let buf_size = size_of::<libc::proc_taskinfo>() as libc::c_int;
            let written = libc::proc_pidinfo(
                libc::getpid(),
                libc::PROC_PIDTASKINFO,
                0,
                (&mut task_info as *mut libc::proc_taskinfo).cast::<libc::c_void>(),
                buf_size,
            );
            let resident = if written == buf_size {
                task_info.pti_resident_size
            } else {
                0
            };

            let mut usage: libc::rusage = zeroed();
            let peak = if libc::getrusage(libc::RUSAGE_SELF, &mut usage) == 0 && usage.ru_maxrss > 0
            {
                // On macOS/Darwin, `ru_maxrss` is reported in bytes.
                (usage.ru_maxrss as u64).max(resident)
            } else {
                resident
            };

            ProcessMemoryMetrics {
                working_set_bytes: resident,
                private_bytes: resident,
                peak_working_set_bytes: peak,
            }
        }
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        ProcessMemoryMetrics::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_nonzero_process_memory_on_windows() {
        let mem = sample_process_memory();
        #[cfg(any(windows, target_os = "macos"))]
        {
            assert!(mem.working_set_bytes > 0);
            assert!(mem.private_bytes > 0);
            assert!(mem.peak_working_set_bytes >= mem.working_set_bytes);
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            assert_eq!(mem, ProcessMemoryMetrics::default());
        }
    }
}
