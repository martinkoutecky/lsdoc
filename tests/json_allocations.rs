//! `blocks_to_json` allocates per node only what `serde` needs for that node: one buffer per
//! leaf, and nothing more for a position map.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

struct Counting;

static COUNTING: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            CALLS.fetch_add(1, Ordering::Relaxed);
        }
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            CALLS.fetch_add(1, Ordering::Relaxed);
        }
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Allocation and reallocation calls made by `write`.
fn allocations(write: impl FnOnce() -> String) -> usize {
    CALLS.store(0, Ordering::Relaxed);
    COUNTING.store(true, Ordering::Relaxed);
    let out = write();
    COUNTING.store(false, Ordering::Relaxed);
    let calls = CALLS.load(Ordering::Relaxed);
    drop(out);
    calls
}

// One test function, so no other thread allocates while counting.
#[test]
fn allocations_per_repeated_input() {
    // (input, format, allocations per repetition beyond the output buffer's growth)
    const CASES: &[(&str, &str, usize)] = &[
        ("```js\nx\n```\n", "md", 1),
        ("#+BEGIN_EXPORT html\nx\n#+END_EXPORT\n", "md", 1),
        ("#+TITLE: x\n", "md", 1),
        ("\\alpha \\Delta{}\n", "md", 6),
        ("[[a]] [[b]] [[c]]\n", "md", 12),
    ];
    for &(input, format, per_repetition) in CASES {
        let counts: Vec<(usize, usize)> = [1000, 2000]
            .iter()
            .map(|&n| {
                let tree = lsdoc::parse(&input.repeat(n), format);
                let plain = allocations(|| lsdoc::blocks_to_json(&tree).unwrap());
                let mapped =
                    allocations(|| lsdoc::blocks_to_json_mapped(&tree, &|p| p + 1).unwrap());
                (plain, mapped)
            })
            .collect();
        eprintln!("{input:?}: {counts:?}");
        for &(plain, mapped) in &counts {
            assert_eq!(mapped, plain, "{input:?}: a map costs no allocation");
        }
        let per = (counts[1].0 - counts[0].0) as f64 / 1000.0;
        assert!(
            (per - per_repetition as f64).abs() < 0.05,
            "{input:?}: {per} allocations per repetition"
        );
    }
}
