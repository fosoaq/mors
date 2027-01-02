//! Runs the calling thread at a lower priority, so a search never takes the game's frames.
//! Plain system calls declared here: the core has no dependencies.

/// Lowers the priority of the calling thread (not the process).
pub fn lower() {
    #[cfg(target_os = "macos")]
    // SAFETY: a libc call with plain integers; it only changes the calling thread's class.
    unsafe {
        unsafe extern "C" {
            fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
        }
        // QOS_CLASS_UTILITY: long work the user does not wait for.
        pthread_set_qos_class_self_np(0x11, 0);
    }
    #[cfg(target_os = "linux")]
    // SAFETY: a libc call with plain integers; on Linux `who` 0 is the calling thread.
    unsafe {
        unsafe extern "C" {
            fn setpriority(which: i32, who: u32, priority: i32) -> i32;
        }
        setpriority(0, 0, 10);
    }
    #[cfg(windows)]
    // SAFETY: kernel32 calls on the calling thread's own pseudo handle.
    unsafe {
        unsafe extern "system" {
            fn GetCurrentThread() -> isize;
            fn SetThreadPriority(thread: isize, priority: i32) -> i32;
        }
        // THREAD_PRIORITY_BELOW_NORMAL
        SetThreadPriority(GetCurrentThread(), -1);
    }
}
