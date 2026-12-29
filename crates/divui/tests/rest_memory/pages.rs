//! Account for current-process pages after the timed interval on Win64.
//! Query metadata only. Names are used to classify mappings, never opened.

#[derive(Default)]
#[repr(C)]
struct Region {
    address: usize,
    base: usize,
    allocation_flags: u32,
    partition: u16,
    length: usize,
    state: u32,
    protect: u32,
    kind: u32,
}

#[derive(Default, Clone, Copy)]
#[repr(C)]
struct Page {
    address: usize,
    flags: usize,
}

#[derive(Default)]
#[repr(C)]
struct Heap {
    size: u32,
    allocated: usize,
    committed: usize,
    reserved: usize,
    maximum: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualQuery(address: usize, region: &mut Region, len: usize) -> usize;
    fn K32GetMappedFileNameW(process: isize, address: usize, name: *mut u16, length: u32) -> u32;
    fn K32QueryWorkingSetEx(process: isize, pages: *mut Page, bytes: u32) -> i32;
    fn GetCurrentProcess() -> isize;
    fn GetCurrentThreadStackLimits(low: &mut usize, high: &mut usize);
    fn GetProcessHeap() -> isize;
    fn HeapSummary(handle: isize, flags: u32, summary: &mut Heap) -> i32;
    fn PssCaptureSnapshot(process: isize, flags: u32, context: u32, snapshot: &mut isize) -> u32;
    fn PssQuerySnapshot(snapshot: isize, class: u32, info: &mut ThreadInfo, bytes: u32) -> u32;
    fn PssFreeSnapshot(process: isize, snapshot: isize) -> u32;
}

#[derive(Default)]
#[repr(C)]
struct ThreadInfo {
    count: u32,
    context_length: u32,
}

// Ask for thread metadata only, after taking all memory measurements.
fn thread_count() -> u32 {
    const CAPTURE_THREADS: u32 = 0x80;
    const QUERY_THREAD_INFORMATION: u32 = 5;
    let mut snapshot = 0;
    let mut info = ThreadInfo::default();
    // SAFETY: The snapshot is of this process. Both outputs live across
    // their calls, and we release the snapshot even on query failure.
    unsafe {
        let process = GetCurrentProcess();
        assert_eq!(
            PssCaptureSnapshot(process, CAPTURE_THREADS, 0, &mut snapshot),
            0
        );
        let status = PssQuerySnapshot(
            snapshot,
            QUERY_THREAD_INFORMATION,
            &mut info,
            size_of::<ThreadInfo>() as u32,
        );
        assert_eq!(PssFreeSnapshot(process, snapshot), 0);
        assert_eq!(status, 0);
    }
    info.count
}

const PRIVATE: u32 = 0x20000;
const IMAGE: u32 = 0x1000000;
const COMMITTED: u32 = 0x1000;
const GUARD: u32 = 0x100;
const PAGE: usize = 4096;

fn group(region: &Region, stack: usize) -> &'static str {
    if region.base == stack {
        return "main_stack";
    }
    if region.kind == PRIVATE {
        return "private";
    }
    let mut path = [0u16; 512];
    // SAFETY: This process, a queried mapping address and a writable
    // buffer whose size is given in UTF-16 units.
    let n = unsafe {
        K32GetMappedFileNameW(
            GetCurrentProcess(),
            region.address,
            path.as_mut_ptr(),
            path.len() as u32,
        )
    };
    let name = String::from_utf16_lossy(&path[..n as usize]).to_ascii_lowercase();
    let file = name.rsplit('\\').next().unwrap();
    if [".ttf", ".otf", ".ttc", ".otc"]
        .iter()
        .any(|ext| file.ends_with(ext))
    {
        "font_files"
    } else if file.starts_with("dwrite") || file.contains("fontcache") {
        "font_system"
    } else if file.starts_with("icu") {
        "icu"
    } else if file.starts_with("uiautomation") {
        "automation"
    } else if [
        "opengl",
        "vulkan",
        "nvoglv",
        "atio",
        "ig9icd",
        "igxelpicd",
        "d3d",
        "dxgi",
    ]
    .iter()
    .any(|s| file.starts_with(s))
    {
        "graphics"
    } else if file.ends_with(".exe") {
        "executable"
    } else if region.kind == IMAGE {
        "other_images"
    } else {
        "other_mappings"
    }
}

#[derive(Default)]
struct Totals {
    committed_range: usize,
    resident: usize,
    private: usize,
}

pub fn report() {
    let mut heap = Heap {
        size: size_of::<Heap>() as u32,
        ..Default::default()
    };
    let (mut low, mut high) = (0, 0);
    // SAFETY: Live process heap and writable summary and stack bounds.
    unsafe {
        GetCurrentThreadStackLimits(&mut low, &mut high);
        if HeapSummary(GetProcessHeap(), 0, &mut heap) != 0 {
            println!(
                "process_heap allocated={} committed={} reserved={}",
                heap.allocated, heap.committed, heap.reserved
            );
        }
    }
    println!("stack_reserve={}", high - low);
    let mut totals = std::collections::BTreeMap::<_, Totals>::new();
    let mut address = 0usize;
    let mut guards = 0;
    let mut guarded_base = None;
    let mut region = Region::default();
    let mut pages = [Page::default(); 512];
    // SAFETY: VirtualQuery fills one MEMORY_BASIC_INFORMATION. Iteration
    // ends when the address is beyond this process's range.
    while unsafe { VirtualQuery(address, &mut region, size_of::<Region>()) } != 0 {
        address = region.address + region.length;
        if region.state != COMMITTED {
            continue;
        }
        if region.protect & GUARD != 0 {
            guards += 1;
            guarded_base = Some(region.base);
        }
        // A growing stack has a guard below its committed pages. Other
        // allocations can also use guard pages, so keep this an estimate.
        let category =
            if region.kind == PRIVATE && region.base != low && guarded_base == Some(region.base) {
                "other_guarded"
            } else {
                group(&region, low)
            };
        let total = totals.entry(category).or_default();
        total.committed_range += region.length;
        let mut start = region.address;
        while start < address {
            let count = ((address - start) / PAGE).min(pages.len());
            let batch = &mut pages[..count];
            for p in batch.iter_mut() {
                *p = Page {
                    address: start,
                    flags: 0,
                };
                start += PAGE;
            }
            // SAFETY: Each entry is one PSAPI_WORKING_SET_EX_INFORMATION
            // for this process. Querying it does not fault the page in.
            assert_ne!(
                unsafe {
                    K32QueryWorkingSetEx(
                        GetCurrentProcess(),
                        batch.as_mut_ptr(),
                        size_of_val(batch) as u32,
                    )
                },
                0
            );
            for p in batch {
                if p.flags & 1 != 0 {
                    total.resident += PAGE;
                    if p.flags & (1 << 15) == 0 {
                        total.private += PAGE;
                    }
                }
            }
        }
    }
    println!("guard_regions={guards} threads={}", thread_count());
    for (name, total) in totals {
        println!(
            "pages {name} committed_range={} resident={} private={}",
            total.committed_range, total.resident, total.private
        );
    }
}
