//! How much memory a process really costs.

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;
use windows::core::Owned;

/// The memory in bytes that only exists because of this process, the number in
/// Task Manager. `None` if there is no such process any more.
pub fn private_memory(process: u32) -> Option<usize> {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX2::default();
    let size = size_of_val(&counters) as u32;
    let handle = open(process, PROCESS_QUERY_LIMITED_INFORMATION)?;
    unsafe { K32GetProcessMemoryInfo(*handle, (&raw mut counters).cast(), size) }.ok().ok()?;
    // Windows notes down how much of the structure it has filled in. The last
    // part is new since September 2023, and not every Windows 10 has it.
    if counters.cb == size { Some(counters.PrivateWorkingSetSize) } else { count_private_pages(process) }
}

/// The same for an older Windows. It has to go through all pages of the
/// process, which takes twenty times as long, but still less than a millisecond.
fn count_private_pages(process: u32) -> Option<usize> {
    const PAGE: usize = 4096;
    const IS_SHARED: usize = 1 << 8;
    let handle = open(process, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)?;
    let mut list = vec![0usize; 1];
    // The process may take more pages while it is asked. Then once again.
    for _ in 0..4 {
        let size = size_of_val(list.as_slice()) as u32;
        let is_complete = unsafe { K32QueryWorkingSet(*handle, list.as_mut_ptr().cast(), size) }.as_bool();
        // The first number is how many pages follow, or should have followed.
        let (count, pages) = list.split_first()?;
        if is_complete {
            return Some(pages.iter().take(*count).filter(|page| **page & IS_SHARED == 0).count() * PAGE);
        }
        // Not longer than necessary: the whole list is memory in use as well,
        // and the process that is asked about may be this one.
        list = vec![0; 1 + count + 100];
    }
    None
}

fn open(process: u32, rights: PROCESS_ACCESS_RIGHTS) -> Option<Owned<HANDLE>> {
    unsafe { OpenProcess(rights, false, process).ok().map(|handle| Owned::new(handle)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::process::Family;

    const MEGABYTE: usize = 1024 * 1024;

    #[test]
    fn it_sees_what_a_process_takes_and_gives_back() {
        let own = std::process::id();
        let before = private_memory(own).unwrap();
        let block = vec![1u8; 64 * MEGABYTE];
        let with_block = private_memory(own).unwrap();
        // The other tests take and give back a little at the same time.
        assert!(with_block > before + 48 * MEGABYTE, "{before} {with_block}");
        drop(block);
        assert!(private_memory(own).unwrap() < with_block - 48 * MEGABYTE);
    }

    #[test]
    fn both_ways_come_to_the_same_result() {
        // In this process the other tests are busy, so it takes one of its own.
        let family = Family::new().unwrap();
        let alone = ["platform::memory::tests::both_ways_alone", "--exact", "--ignored"];
        assert!(family.spawn(&alone).unwrap().wait().unwrap().success());
    }

    #[test]
    #[ignore = "only makes sense when `both_ways_come_to_the_same_result` runs it"]
    fn both_ways_alone() {
        let own = std::process::id();
        let (new, old) = (private_memory(own).unwrap(), count_private_pages(own).unwrap());
        assert!(old > MEGABYTE / 4 && new.abs_diff(old) < MEGABYTE / 10, "{new} {old}");
    }

    #[test]
    fn a_process_that_does_not_exist_has_no_memory() {
        for nobody in [0, 0xFFFF_FFFC] {
            assert_eq!((private_memory(nobody), count_private_pages(nobody)), (None, None));
        }
    }
}
