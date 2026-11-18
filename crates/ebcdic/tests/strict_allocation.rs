//! A test-only System delegate observes allocations on the calling thread; production has no allocator hook or unsafe code.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
use ts5250_ebcdic::{
    strict::{StrictCodec, StrictError},
    strict_stream::StrictStreamDecoder,
};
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
fn count_emit_and_atomic_failures_allocate_nothing_in_any_supported_family() {
    let codecs = [
        StrictCodec::new(1208).unwrap(),
        StrictCodec::new(1200).unwrap(),
        StrictCodec::new(37).unwrap(),
        StrictCodec::new(939).unwrap(),
        StrictCodec::new(16684).unwrap(),
    ];
    let text = ["A", "A", "A", "€\u{f}一", "一"];
    let bytes: [&[u8]; 5] = [
        &[65],
        &[0, 65],
        &[0xc1],
        &[0xe1, 15, 14, 0x45, 0x41, 15],
        &[0x45, 0x41],
    ];
    let mut output = [[0xa5; 32]; 5];
    let mut passed = [false; 5];
    let mut empty = [];
    TRACK.with(|track| track.set((false, 0)));
    TRACK.with(|track| track.set((true, 0)));
    for index in 0..5 {
        let codec = codecs[index];
        let encoded = codec.encoded_len(text[index]);
        let emitted = codec.encode_into(text[index], &mut output[index]);
        let decoded = codec.decoded_len(bytes[index]);
        let decoded_emit = codec.decode_into(bytes[index], &mut output[index]);
        passed[index] = encoded.is_ok()
            && emitted == encoded
            && decoded == Ok(text[index].len())
            && decoded_emit == decoded;
    }
    let short = codecs[0].encode_into("A", &mut empty);
    let invalid = codecs[1].decode_into(&[0, 65, 0xd8, 0], &mut output[0]);
    let unmappable = codecs[2].encode_into("A😀", &mut output[1]);
    let count = TRACK.with(|track| {
        let (_, count) = track.get();
        track.set((false, count));
        count
    });
    assert_eq!(count, 0);
    assert!(passed.into_iter().all(|ok| ok));
    assert_eq!(short, Err(StrictError::OutputTooSmall));
    assert_eq!(invalid, Err(StrictError::InvalidText));
    assert_eq!(unmappable, Err(StrictError::Unmappable));
}

#[test]
fn streaming_count_emit_carry_and_finish_allocate_nothing() {
    let cases: &[(u32, &[u8], &[u8])] = &[
        (1208, &[0xf0, 0x9f], &[0x98, 0x80]),
        (1200, &[0xd8, 0x3d, 0xde], &[0]),
        (1202, &[0x3d, 0xd8, 0], &[0xde]),
        (37, &[0xc1], &[0xc2]),
        (939, &[14, 0x45], &[0x41, 15]),
        (16684, &[0x45], &[0x41]),
    ];
    for &(ccsid, first, last) in cases {
        let codec = StrictCodec::new(ccsid).unwrap();
        let mut output = [0; 8];
        TRACK.with(|track| track.set((true, 0)));
        let mut stream = StrictStreamDecoder::new(codec);
        let first_count = stream.decoded_len(first);
        let first_output = stream.decode_into(first, &mut output);
        let last_count = stream.decoded_len(last);
        let overflow = stream.decode_into(last, &mut []);
        let last_output = stream.decode_into(last, &mut output);
        let complete = stream.finish();
        let count = TRACK.with(|track| {
            let (_, count) = track.get();
            track.set((false, 0));
            count
        });
        assert_eq!(count, 0, "CCSID {ccsid}");
        assert_eq!(first_output, first_count);
        assert_eq!(overflow, Err(StrictError::OutputTooSmall));
        assert_eq!(last_output, last_count);
        assert_eq!(complete, Ok(()));
    }
}
