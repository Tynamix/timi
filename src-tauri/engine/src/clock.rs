//! Local calendar arithmetic for the embedded engine. Every conversion asks the
//! operating system for the offset at that exact instant, so DST transitions in
//! past and future years use their own rules instead of today's offset.

use boa_engine::context::HostHooks;

pub struct SystemClock;

impl HostHooks for SystemClock {
    fn local_timezone_offset_seconds(&self, unix_time_seconds: i64) -> i32 {
        offset_seconds(unix_time_seconds).unwrap_or(0)
    }
}

#[cfg(unix)]
extern "C" {
    fn tzset();
}

#[cfg(unix)]
fn offset_seconds(seconds: i64) -> Option<i32> {
    let time: libc::time_t = seconds.try_into().ok()?;
    let mut local: libc::tm = unsafe { std::mem::zeroed() };
    // localtime_r reads TZ and the system zone database on every call.
    unsafe {
        tzset();
        if libc::localtime_r(&time, &mut local).is_null() {
            return None;
        }
    }
    i32::try_from(local.tm_gmtoff).ok()
}

#[cfg(windows)]
fn offset_seconds(seconds: i64) -> Option<i32> {
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{
            FileTimeToSystemTime, GetDynamicTimeZoneInformation, SystemTimeToFileTime,
            SystemTimeToTzSpecificLocalTimeEx, DYNAMIC_TIME_ZONE_INFORMATION, TIME_ZONE_ID_INVALID,
        },
    };
    // FILETIME counts 100 ns intervals since 1601-01-01 UTC.
    const EPOCH_DIFFERENCE: i64 = 11_644_473_600;
    let ticks = seconds
        .checked_add(EPOCH_DIFFERENCE)
        .filter(|value| *value >= 0)?
        .checked_mul(10_000_000)?;
    let utc_file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    unsafe {
        // Re-read each time: users can change the time zone while timi runs.
        let mut zone: DYNAMIC_TIME_ZONE_INFORMATION = std::mem::zeroed();
        if GetDynamicTimeZoneInformation(&mut zone) == TIME_ZONE_ID_INVALID {
            return None;
        }
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        let mut local_file: FILETIME = std::mem::zeroed();
        // The dynamic (year-specific) rules select the historical or future DST
        // schedule for the requested instant's year.
        if FileTimeToSystemTime(&utc_file, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTimeEx(&zone, &utc, &mut local) == 0
            || SystemTimeToFileTime(&local, &mut local_file) == 0
        {
            return None;
        }
        let local_ticks =
            (i64::from(local_file.dwHighDateTime) << 32) | i64::from(local_file.dwLowDateTime);
        i32::try_from((local_ticks - ticks) / 10_000_000).ok()
    }
}

#[cfg(not(any(unix, windows)))]
fn offset_seconds(_seconds: i64) -> Option<i32> {
    None
}
