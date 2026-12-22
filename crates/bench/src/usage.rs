//! What a program costs: processor, memory, threads.

use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    GetProcessHandleCount, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

pub struct Usage {
    /// Share of one processor core, in percent.
    pub load: f64,
    /// Memory nobody else can use, in megabytes.
    pub private: f64,
    pub working_set: f64,
    pub handles: u32,
}

struct Process(HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Process {
    fn seconds(&self) -> f64 {
        let [mut created, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
        let known = unsafe { GetProcessTimes(self.0, &mut created, &mut ended, &mut kernel, &mut user) };
        known.expect("the program has gone");
        [kernel, user]
            .iter()
            .map(|t| (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) as f64 / 1e7)
            .sum()
    }
}

/// Watches a program for a while.
pub fn of(process: u32, time: Duration) -> Usage {
    let process = Process(
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) }.expect("a running program"),
    );
    let (start, before) = (Instant::now(), process.seconds());
    std::thread::sleep(time);
    let load = 100. * (process.seconds() - before) / start.elapsed().as_secs_f64();
    let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
    let mut handles = 0;
    unsafe {
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        GetProcessMemoryInfo(process.0, (&raw mut memory).cast::<PROCESS_MEMORY_COUNTERS>(), size)
            .expect("memory");
        GetProcessHandleCount(process.0, &mut handles).expect("handles");
    }
    let mb = |bytes: usize| bytes as f64 / f64::from(1 << 20);
    Usage { load, private: mb(memory.PrivateUsage), working_set: mb(memory.WorkingSetSize), handles }
}

/// First program running with this file name.
pub fn find(name: &str) -> Option<u32> {
    unsafe {
        let all = Process(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = Process32FirstW(all.0, &mut entry);
        while found.is_ok() {
            let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case(name) {
                return Some(entry.th32ProcessID);
            }
            found = Process32NextW(all.0, &mut entry);
        }
        None
    }
}
