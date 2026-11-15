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

/// Borrowed native-frame validation may clone only the existing transaction scratch, never attacker-sized decode arrays.
#[test]
fn malformed_saved_payload_is_fully_preflighted_before_decoded_arrays() {
    use ts5250_tn5250::{datastream::effects::Effect, protocol::gds::parse_record};
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    let saved = s
        .apply_record(&build_record(2, &[4, 2], RecordOptions::default()).unwrap())
        .unwrap();
    let bytes = saved
        .effects
        .iter()
        .find_map(|e| {
            if let Effect::SendRecord(b) = e {
                Some(b.as_slice())
            } else {
                None
            }
        })
        .unwrap();
    let mut body = parse_record(bytes).unwrap().data.to_vec();
    let final_tag = 2 + 48 + 1919 * 12 + 7;
    body[final_tag] = 255;
    let record = build_record(5, &body, RecordOptions::default()).unwrap();
    let (result, count) = counted(|| s.apply_record(&record));
    assert_eq!(result.unwrap_err(), DisplayError::InvalidSavedPayload);
    assert_eq!(
        count, 1,
        "only the existing exact-length physical scratch, no decoded array"
    );
}

/// Effect and complete-record limits reject a real immediate reply after scratch only, before any body/GDS/effect buffer exists.
#[test]
fn immediate_reply_preflights_resource_failure_before_output_allocations() {
    for limits in [
        DisplayLimits {
            max_effects: 0,
            ..Default::default()
        },
        DisplayLimits {
            max_reply_bytes: 12,
            ..Default::default()
        },
    ] {
        let mut s = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            limits,
        )
        .unwrap();
        let record = build_record(6, &[], RecordOptions::default()).unwrap();
        let (result, count) = counted(|| s.apply_record(&record));
        assert!(matches!(result, Err(DisplayError::Limit { .. })));
        assert_eq!(
            count, 1,
            "only bounded transaction physical scratch may allocate"
        );
    }
}

/// A rejected screen reply counts its complete record before allocating private body, record or effect storage.
#[test]
fn screen_reply_capacity_rejection_allocates_only_existing_transaction_scratch() {
    for limits in [
        DisplayLimits {
            max_effects: 0,
            ..Default::default()
        },
        DisplayLimits {
            max_reply_bytes: 1929,
            ..Default::default()
        },
    ] {
        let mut s = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            limits,
        )
        .unwrap();
        let record = build_record(2, &[4, 0x62], RecordOptions::default()).unwrap();
        let (result, count) = counted(|| s.apply_record(&record));
        assert!(matches!(result, Err(DisplayError::Limit { .. })));
        assert_eq!(count, 1);
    }
}
