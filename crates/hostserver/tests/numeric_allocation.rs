//! A test-only System delegate observes allocations on the calling thread; production has no allocator hook or unsafe code.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
use ts5250_hostserver::numeric::{Decimal, DecimalType, NumericError};
thread_local! {static TRACK:Cell<(bool,usize)>=const {Cell::new((false,0))};}
struct Counting;
/// Track calls, not allocator internals or addresses; TLS is initialized before the measured interval.
fn allocated() {
    let _ = TRACK.try_with(|track| {
        let (active, count) = track.get();
        if active {
            track.set((true, count + 1));
        }
    });
}
// SAFETY: every operation delegates the original layout, pointer and size directly to System; the observer neither allocates nor touches managed memory.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        allocated();
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        allocated();
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        allocated();
        unsafe { System.realloc(pointer, layout, size) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;
#[test]
fn shared_count_validate_and_emit_do_not_allocate() {
    let value = Decimal::new(true, vec![9; 63], 63).unwrap();
    let kinds = [
        DecimalType::Packed {
            digits: 63,
            scale: 63,
        },
        DecimalType::Zoned {
            digits: 63,
            scale: 63,
        },
    ];
    let mut wire = [[0xA5; 64]; 2];
    let mut digits = [[0xA5; 64]; 2];
    let mut passed = [false; 2];
    TRACK.with(|track| track.set((true, 0)));
    for (i, kind) in kinds.into_iter().enumerate() {
        let width = kind.width();
        let count = kind.encoded_len(&value);
        let emit = kind.encode_into(&value, &mut wire[i]);
        let wire_len = if i == 0 { 32 } else { 63 };
        let decoded = kind.decoded_len(&wire[i][..wire_len]);
        let decoded_emit = kind.decode_into(&wire[i][..wire_len], &mut digits[i]);
        passed[i] = width == Ok(wire_len)
            && count == width
            && emit == count
            && decoded == Ok(63)
            && decoded_emit == Ok(true);
    }
    let short = kinds[0].encode_into(&value, &mut []);
    let invalid = kinds[1].decode_into(&[0; 63], &mut digits[0]);
    let allocations = TRACK.with(|track| {
        let (_, count) = track.get();
        track.set((false, count));
        count
    });
    assert_eq!(allocations, 0);
    assert!(passed.into_iter().all(|v| v));
    assert!(digits[1][..63].iter().all(|&v| v == 9));
    assert_eq!(short, Err(NumericError::OutputTooSmall));
    assert_eq!(invalid, Err(NumericError::InvalidDecimal));
}

#[test]
fn sql_wire_count_and_caller_buffer_emit_do_not_allocate() {
    use ts5250_hostserver::database::{
        error::DatabaseErrorKind,
        limits::{DatabaseLimits, WorkBudget},
        wire::{RequestFields, RequestPlan},
    };
    let mut session = WorkBudget::new(DatabaseLimits::default());
    let mut execution = session.execution();
    let mut work = execution.operation(&mut session).unwrap();
    let payload = [0xA5; 17];
    let parameters: [(u16, &[u8]); 1] = [(0x3807, &payload)];
    let mut out = [0xA5; 80];
    let mut short = [0xA5; 39];
    TRACK.with(|track| track.set((true, 0)));
    let result =
        RequestPlan::new(RequestFields::default(), &parameters, &mut work).and_then(|plan| {
            let count = plan.encoded_len(&mut work)?;
            let written = plan.encode_into(&mut out, &mut work)?;
            let rejected = plan.encode_into(&mut short, &mut work);
            Ok((count, written, rejected))
        });
    let allocations = TRACK.with(|track| {
        let (_, count) = track.get();
        track.set((false, count));
        count
    });
    assert_eq!(allocations, 0);
    let (count, written, rejected) = result.unwrap();
    assert_eq!((count, written), (63, 63));
    assert_eq!(
        rejected.unwrap_err().kind(),
        DatabaseErrorKind::OutputTooSmall
    );
    assert_eq!(short, [0xA5; 39]);
    assert!(out[63..].iter().all(|&byte| byte == 0xA5));
}

#[test]
fn sql_attribute_planning_and_caller_buffer_encoding_do_not_allocate() {
    use ts5250_hostserver::database::{
        attributes::{Attribute, AttributeRequest, AttributeTarget},
        error::DatabaseErrorKind,
        limits::{DatabaseLimits, WorkBudget},
    };
    let mut session = WorkBudget::new(DatabaseLimits::default());
    let mut execution = session.execution();
    let mut work = execution.operation(&mut session).unwrap();
    let settings = [
        Attribute::ClientCcsid(1208),
        Attribute::ClientFunctionalLevel("V7R2M01   "),
        Attribute::IsoDate,
        Attribute::IsoTime,
        Attribute::AutoCommit(true),
        Attribute::TrueAutoCommitSupport(true),
    ];
    let mut out = [0xA5; 104];
    let mut short = [0xA5; 100];
    TRACK.with(|track| track.set((true, 0)));
    let result = AttributeRequest::set(AttributeTarget::default(), &settings, &mut work).and_then(
        |request| {
            let length = request.encoded_len(&mut work)?;
            let written = request.encode_into(&mut out, &mut work)?;
            let rejected = request.encode_into(&mut short, &mut work);
            Ok((length, written, rejected))
        },
    );
    let allocations = TRACK.with(|track| {
        let (_, count) = track.get();
        track.set((false, count));
        count
    });
    assert_eq!(allocations, 0);
    let (length, written, rejected) = result.unwrap();
    assert_eq!((length, written), (101, 101));
    assert_eq!(
        rejected.unwrap_err().kind(),
        DatabaseErrorKind::OutputTooSmall
    );
    assert_eq!(short, [0xA5; 100]);
    assert_eq!(&out[101..], &[0xA5; 3]);
}
