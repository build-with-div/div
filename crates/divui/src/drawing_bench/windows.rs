//! CPU time and current working set of this process only.
use std::ffi::c_void;
type Process = *mut c_void;
#[repr(C)]
#[derive(Default)]
struct Time {
    low: u32,
    high: u32,
}
impl Time {
    fn ticks(&self) -> u64 {
        u64::from(self.low) | (u64::from(self.high) << 32)
    }
}
#[repr(C)]
#[derive(Default)]
struct Counters {
    size: u32,
    faults: u32,
    peak: usize,
    working_set: usize,
    quotas_and_pagefile: [usize; 6],
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> Process;
    fn GetProcessTimes(
        process: Process,
        start: *mut Time,
        end: *mut Time,
        kernel: *mut Time,
        user: *mut Time,
    ) -> i32;
    fn K32GetProcessMemoryInfo(process: Process, counters: *mut Counters, size: u32) -> i32;
}
pub(super) fn sample() -> (f64, f64) {
    let mut memory = Counters {
        size: std::mem::size_of::<Counters>() as u32,
        ..Default::default()
    };
    let (mut start, mut end, mut kernel, mut user) = (
        Time::default(),
        Time::default(),
        Time::default(),
        Time::default(),
    );
    // SAFETY: the pseudo handle denotes our own process. The output buffers
    // have the layout and sizes of FILETIME and PROCESS_MEMORY_COUNTERS.
    unsafe {
        let process = GetCurrentProcess();
        assert_ne!(
            GetProcessTimes(process, &mut start, &mut end, &mut kernel, &mut user),
            0
        );
        assert_ne!(
            K32GetProcessMemoryInfo(process, &mut memory, memory.size),
            0
        );
    }
    (
        (kernel.ticks() + user.ticks()) as f64 / 10_000.,
        memory.working_set as f64 / 1_048_576.,
    )
}
