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

/// Work at full speed until this is dropped. Windows slows down programs whose
/// window is minimised or covered, on some computers to half the speed.
pub struct FullSpeed(());

impl FullSpeed {
    pub fn new() -> Self {
        throttling(Some(false));
        Self(())
    }
}

impl Drop for FullSpeed {
    fn drop(&mut self) {
        throttling(None);
    }
}

/// Slow this program down, never slow it down, or with `None` let Windows
/// decide. Older versions of Windows refuse, and nothing is lost.
#[cfg(windows)]
fn throttling(slow: Option<bool>) {
    use windows::Win32::System::Threading::{
        GetCurrentProcess, ProcessPowerThrottling, SetProcessInformation, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
    };
    let speed = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: if slow.is_some() { speed } else { 0 },
        StateMask: if slow == Some(true) { speed } else { 0 },
    };
    // SAFETY: Windows reads one struct of the size given, for this process only.
    let _ = unsafe {
        SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&raw const state).cast(), size_of_val(&state) as u32)
    };
}

#[cfg(not(windows))]
fn throttling(_slow: Option<bool>) {}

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
