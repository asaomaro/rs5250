//! Count allocations only around the library call; inputs/TLS/assert formatting are prepared outside the window.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
use ts5250_tn5250::{
    datastream::{DisplayConfig, DisplayState, error::DisplayError, limits::DisplayLimits},
    protocol::gds::{RecordOptions, build_record},
    terminal_type::ScreenSize,
};
thread_local! {static TRACK:Cell<bool>=const{Cell::new(false)};static ALLOCS:Cell<usize>=const{Cell::new(0)};}
struct Counting;
/// Delegate ownership unchanged to System; only this thread's explicit bounded window is counted.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        TRACK.with(|on| {
            if on.get() {
                ALLOCS.with(|n| n.set(n.get() + 1));
            }
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        TRACK.with(|on| {
            if on.get() {
                ALLOCS.with(|n| n.set(n.get() + 1));
            }
        });
        unsafe { System.realloc(ptr, layout, size) }
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;
/// Turning tracking off before returning avoids counting assertions/error rendering or other harness activity.
fn counted<T>(call: impl FnOnce() -> T) -> (T, usize) {
    TRACK.with(|on| on.set(false));
    ALLOCS.with(|n| n.set(0));
    TRACK.with(|on| on.set(true));
    let value = call();
    TRACK.with(|on| on.set(false));
    (value, ALLOCS.with(Cell::get))
}
/// Fixed display errors must not first allocate a dynamic wire diagnostic that is discarded during mapping.
#[test]
fn malformed_headers_allocate_nothing_and_truncated_operands_only_clone_the_bounded_scratch() {
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    for bytes in [vec![], vec![0], vec![0; 10]] {
        let (result, count) = counted(|| s.apply_record(&bytes));
        assert!(matches!(result, Err(DisplayError::MalformedRecord)));
        assert_eq!(count, 0);
    }
    for body in [
        vec![4, 17, 0],
        vec![4, 17, 0, 0, 17, 1],
        vec![4, 17, 0, 0, 16, 0],
        vec![4, 17, 0, 0, 1, 7, 0],
    ] {
        let bytes = build_record(2, &body, RecordOptions::default()).unwrap();
        let (result, count) = counted(|| s.apply_record(&bytes));
        assert!(matches!(result, Err(DisplayError::Truncated { .. })));
        assert_eq!(
            count, 1,
            "only the exact-length physical-cell scratch may allocate"
        );
    }
}
