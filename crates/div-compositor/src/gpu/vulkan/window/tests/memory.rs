//! Headless Linux diagnostic. glibc totals include mmap allocations made
//! through malloc but exclude any mappings created directly by the driver.
use super::*;
use crate::gpu::tests::{scene, Sample};

#[repr(C)]
struct Heap {
    arena: usize,
    small: [usize; 4],
    mapped: usize,
    high_water: usize,
    live: usize,
    spare: [usize; 2],
}

fn sample(label: &str) {
    unsafe extern "C" {
        fn mallinfo2() -> Heap;
    }
    // SAFETY: glibc 2.33+ returns ten size_t fields by value.
    let heap = unsafe { mallinfo2() };
    eprintln!(
        "headless {label} heap_live={} heap_reserved={}",
        heap.live + heap.mapped,
        heap.arena + heap.mapped
    );
}

pub(super) fn measure_release(open: fn() -> VulkanWindow) {
    let picture = scene(Sample::Text, 1000., 800., 1.);
    sample("before");
    let mut window = open();
    let context = Rc::downgrade(&window.0.device.context);
    let instance = Arc::downgrade(&window.0.device.context.borrow().device.instance);
    sample("ready");
    for _ in 0..5 {
        assert_eq!(
            window.render(&picture, (1000, 800)).unwrap(),
            WindowFrame::Presented
        );
    }
    sample("active");
    drop(window);
    assert!(context.upgrade().is_none());
    assert!(instance.upgrade().is_none());
    std::thread::sleep(std::time::Duration::from_secs(1));
    sample("released");
}
