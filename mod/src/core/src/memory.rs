//! How much memory the game takes now, asked of the system: the figure its own task manager shows.

/// Bytes; none where the system won't say.
#[cfg(target_os = "macos")]
pub fn used() -> Option<u64> {
    /// `rusage_info_v0` of <libproc.h>.
    #[repr(C)]
    struct Usage {
        uuid: [u8; 16],
        user_time: u64,
        system_time: u64,
        pkg_idle_wakeups: u64,
        interrupt_wakeups: u64,
        pageins: u64,
        wired: u64,
        resident: u64,
        footprint: u64,
        started: u64,
        exited: u64,
    }
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut Usage) -> i32;
    }
    let mut usage = Usage {
        uuid: [0; 16],
        user_time: 0,
        system_time: 0,
        pkg_idle_wakeups: 0,
        interrupt_wakeups: 0,
        pageins: 0,
        wired: 0,
        resident: 0,
        footprint: 0,
        started: 0,
        exited: 0,
    };
    let done = unsafe { proc_pid_rusage(std::process::id() as i32, 0, &raw mut usage) };
    (done == 0).then_some(usage.footprint)
}

#[cfg(target_os = "linux")]
pub fn used() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
    line.split_whitespace().next()?.parse::<u64>().ok().map(|kb| kb * 1024)
}

#[cfg(windows)]
pub fn used() -> Option<u64> {
    /// `PROCESS_MEMORY_COUNTERS`.
    #[repr(C)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quotas: [usize; 4],
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, size: u32) -> i32;
    }
    let size = std::mem::size_of::<Counters>() as u32;
    let mut counters = Counters {
        cb: size,
        page_faults: 0,
        peak_working_set: 0,
        working_set: 0,
        quotas: [0; 4],
        pagefile: 0,
        peak_pagefile: 0,
    };
    let done = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &raw mut counters, size) };
    (done != 0).then_some(counters.working_set as u64)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn used() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_system_says() {
        let used = super::used().expect("asked");
        assert!(used > 1 << 20 && used < 1 << 40, "{used}");
    }
}
