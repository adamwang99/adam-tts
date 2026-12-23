//! Keeping the computer awake while reading.

/// Hold off sleep on this thread, or let the computer sleep again. The display
/// may still turn off as the user set it.
#[cfg(windows)]
pub fn keep_awake(on: bool) {
    use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
    let flags = if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
    // SAFETY: takes plain flags and touches nothing of ours.
    unsafe {
        SetThreadExecutionState(flags);
    }
}

#[cfg(not(windows))]
pub fn keep_awake(_on: bool) {}

/// Whether Windows is ending the session, so nothing new should be started.
#[cfg(windows)]
pub fn session_is_ending() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
    // SAFETY: reads one number.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

#[cfg(not(windows))]
pub fn session_is_ending() -> bool {
    false
}
