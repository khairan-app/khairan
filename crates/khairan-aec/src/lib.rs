//! Echo cancellation for the macOS sidecar, which is in Swift: `khairan-audio-common`'s canceller
//! (WebRTC AEC3), the one of the Linux and Windows sidecars, behind a C interface.
//!
//! Its header is `audio/KhairanAudio/Sources/KhairanAEC/include/KhairanAEC.h`: a change here is made there
//! too. Apple's own echo cancellation is not used: while an app has it on, the other apps get the
//! Mac's built-in microphone 25 to 30 dB lower, so whoever is in a call is heard from far away
//! (`docs/decisions.md`, D-038).
#![cfg(target_os = "macos")]

use khairan_audio_common::aec::EchoCanceller3;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// A canceller and the last samples it returned, which the caller reads in place.
#[derive(Debug)]
pub struct KhairanAec {
    canceller: EchoCanceller3,
    out: Vec<f32>,
}

/// The `count` samples at `samples`; none for a null pointer.
///
/// # Safety
///
/// `samples` is null, or points to `count` floats that nothing writes to for `'a`.
#[expect(unsafe_code, reason = "samples handed over by the Swift sidecar as a pointer and a count")]
unsafe fn slice<'a>(samples: *const f32, count: usize) -> &'a [f32] {
    if samples.is_null() || count == 0 {
        return &[];
    }
    // SAFETY: not null, and the caller vouches for `count` floats left alone for `'a`.
    unsafe { std::slice::from_raw_parts(samples, count) }
}

/// A canceller for 16 kHz mono sound, or null when it cannot be made. Freed with [`khairan_aec_free`].
#[expect(unsafe_code, reason = "exported to the Swift sidecar")]
#[unsafe(no_mangle)]
pub extern "C" fn khairan_aec_new() -> *mut KhairanAec {
    let made = catch_unwind(EchoCanceller3::new).ok().flatten();
    made.map_or(std::ptr::null_mut(), |canceller| Box::into_raw(Box::new(KhairanAec { canceller, out: vec![] })))
}

/// Frees a canceller. Nothing happens for null.
///
/// # Safety
///
/// `aec` is null or comes from [`khairan_aec_new`], and is not used again.
#[expect(unsafe_code, reason = "exported to the Swift sidecar")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn khairan_aec_free(aec: *mut KhairanAec) {
    if !aec.is_null() {
        // SAFETY: made by `Box::into_raw` in `khairan_aec_new`, and given back once.
        drop(unsafe { Box::from_raw(aec) });
    }
}

/// The sound that is played: what will be looked for in the microphone.
///
/// # Safety
///
/// `aec` comes from [`khairan_aec_new`] and no other call uses it meanwhile; `samples` points to `count` floats.
#[expect(unsafe_code, reason = "exported to the Swift sidecar")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn khairan_aec_render(aec: *mut KhairanAec, samples: *const f32, count: usize) {
    // SAFETY: null or valid, and used by one call at a time (contract above).
    let Some(aec) = (unsafe { aec.as_mut() }) else { return };
    // SAFETY: same contract as this function's.
    let samples = unsafe { slice(samples, count) };
    // A panic must not cross into Swift, where it would end the capture with the process.
    let _ = catch_unwind(AssertUnwindSafe(|| aec.canceller.render(samples)));
}

/// The microphone: returns it without the echo, a little late, and writes the number of samples to `out_count`. They stay valid
/// until the next call with this canceller.
///
/// # Safety
///
/// As [`khairan_aec_render`]; `out_count` points to a `usize`.
#[expect(unsafe_code, reason = "exported to the Swift sidecar")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn khairan_aec_capture(aec: *mut KhairanAec, samples: *const f32, count: usize, out_count: *mut usize) -> *const f32 {
    // SAFETY: null or valid, and used by one call at a time (contract above).
    let Some(aec) = (unsafe { aec.as_mut() }) else { return std::ptr::null() };
    // SAFETY: same contract as this function's.
    let samples = unsafe { slice(samples, count) };
    // Better the microphone as it came than none.
    aec.out = catch_unwind(AssertUnwindSafe(|| aec.canceller.capture(samples))).unwrap_or_else(|_| samples.to_vec());
    // SAFETY: `out_count` points to a `usize` (contract above).
    unsafe { out_count.write(aec.out.len()) };
    aec.out.as_ptr()
}

/// The microphone's last samples, given to [`khairan_aec_capture`] and not returned yet, as they came. They stay valid until the
/// next call with this canceller.
///
/// # Safety
///
/// As [`khairan_aec_capture`].
#[expect(unsafe_code, reason = "exported to the Swift sidecar")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn khairan_aec_waiting(aec: *mut KhairanAec, out_count: *mut usize) -> *const f32 {
    // SAFETY: null or valid, and used by one call at a time (contract above).
    let Some(aec) = (unsafe { aec.as_mut() }) else { return std::ptr::null() };
    aec.out = aec.canceller.waiting().to_vec();
    // SAFETY: `out_count` points to a `usize` (contract above).
    unsafe { out_count.write(aec.out.len()) };
    aec.out.as_ptr()
}
