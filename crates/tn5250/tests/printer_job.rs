#![cfg(feature = "printer")]
//! Final printer job contracts use the raw GDS owner and the SCS decoder together.
use std::num::NonZeroUsize;
use ts5250_scs::model::{Resource, ScsError, ScsLimits};
use ts5250_tn5250::{
    printer::{
        core::{PrinterCore, PrinterJobEnd, RawPrinterJob},
        job::{PrinterContent, PrinterDecodeError, PrinterDecoder},
    },
    protocol::gds::{RecordOptions, build_record},
};

fn stream() -> PrinterCore {
    let mut core = PrinterCore::new(NonZeroUsize::new(64).unwrap());
    let mut startup = build_record(0, &[0x40; 62], RecordOptions::default()).unwrap();
    startup[4] = 0x80;
    assert!(
        core.apply_record(&startup, false)
            .unwrap()
            .startup
            .is_some()
    );
    core
}

fn job(core: &mut PrinterCore, chunks: &[&[u8]], end: PrinterJobEnd) -> RawPrinterJob {
    for chunk in chunks {
        let frame = build_record(1, chunk, RecordOptions::default()).unwrap();
        assert!(core.apply_record(&frame, false).unwrap().job.is_none());
    }
    let opcode = match end {
        PrinterJobEnd::EndOfJob => 1,
        PrinterJobEnd::Cleared => 2,
    };
    let mut frame = build_record(opcode, &[], RecordOptions::default()).unwrap();
    if end == PrinterJobEnd::EndOfJob {
        frame[7] = 8;
    }
    core.apply_record(&frame, false).unwrap().job.unwrap()
}

#[test]
fn scs_orders_split_between_gds_records_complete_at_the_job_boundary() {
    let mut core = stream();
    let mut decoder = PrinterDecoder::scs(37, ScsLimits::default()).unwrap();
    let bytes = [0xc1, 0x34, 0xc0, 2, 0xc2];
    for split in 0..=bytes.len() {
        let result = decoder
            .decode(job(
                &mut core,
                &[&bytes[..split], &bytes[split..]],
                PrinterJobEnd::EndOfJob,
            ))
            .unwrap();
        assert_eq!(result.end, PrinterJobEnd::EndOfJob);
        assert!(!format!("{result:?}").contains("AB"));
        let PrinterContent::Scs {
            bytes: raw,
            pages,
            truncated_tail,
        } = result.content
        else {
            panic!("expected SCS");
        };
        assert!(!truncated_tail);
        assert_eq!(raw, bytes);
        assert_eq!(pages[0].lines[0], "AB");
    }
}

#[test]
fn incomplete_eoj_stops_decoding_but_clear_keeps_a_labelled_partial_preview() {
    let mut core = stream();
    let mut decoder = PrinterDecoder::scs(37, ScsLimits::default()).unwrap();
    let bytes = [0xc1, 0xc2, 0xc3, 0x2b, 0xfd, 4, 3, 0];
    let cleared = decoder
        .decode(job(&mut core, &[&bytes], PrinterJobEnd::Cleared))
        .unwrap();
    assert_eq!(cleared.end, PrinterJobEnd::Cleared);
    let PrinterContent::Scs {
        bytes: raw,
        pages,
        truncated_tail,
    } = cleared.content
    else {
        panic!("expected SCS");
    };
    assert_eq!(raw, bytes);
    assert!(truncated_tail);
    assert_eq!(pages[0].lines[0], "ABC");
    assert_eq!(
        decoder
            .decode(job(&mut core, &[&bytes], PrinterJobEnd::EndOfJob))
            .unwrap_err(),
        PrinterDecodeError::IncompleteScs
    );
    assert_eq!(
        decoder
            .decode(job(&mut core, &[&[0xc1]], PrinterJobEnd::EndOfJob))
            .unwrap_err(),
        PrinterDecodeError::Closed
    );
}

#[test]
fn transformed_content_keeps_opaque_bytes_and_gds_end_reason() {
    let mut core = stream();
    let mut decoder = PrinterDecoder::host_transformed();
    let opaque = [0x2b, 0xfd, 4, 3, 0];
    for end in [PrinterJobEnd::EndOfJob, PrinterJobEnd::Cleared] {
        let result = decoder.decode(job(&mut core, &[&opaque], end)).unwrap();
        assert_eq!(result.end, end);
        let PrinterContent::HostTransformed { bytes } = result.content else {
            panic!("expected transformed data");
        };
        assert_eq!(bytes, opaque);
    }
}

#[test]
fn scs_input_limit_is_checked_independently_of_the_gds_job_limit() {
    let mut core = stream();
    let mut decoder = PrinterDecoder::scs(
        37,
        ScsLimits {
            max_input_bytes: 2,
            ..ScsLimits::default()
        },
    )
    .unwrap();
    let result = decoder.decode(job(
        &mut core,
        &[&[0xc1, 0xc2, 0xc3]],
        PrinterJobEnd::EndOfJob,
    ));
    assert_eq!(
        result.unwrap_err(),
        PrinterDecodeError::Scs(ScsError::LimitExceeded {
            resource: Resource::InputBytes,
            limit: 2
        })
    );
}

#[test]
fn spcc_carries_between_jobs_on_one_decoder_and_never_to_a_new_decoder() {
    let mut core = stream();
    let mut continued = PrinterDecoder::scs(939, ScsLimits::default()).unwrap();
    let spcc = [0x2b, 0xfd, 4, 3, 0, 0];
    continued
        .decode(job(&mut core, &[&spcc], PrinterJobEnd::EndOfJob))
        .unwrap();
    let mut fresh = PrinterDecoder::scs(939, ScsLimits::default()).unwrap();
    let shifts = [0x0e, 0x0f, 0xc1];
    for (decoder, expected) in [(&mut continued, 0), (&mut fresh, 1)] {
        let result = decoder
            .decode(job(&mut core, &[&shifts], PrinterJobEnd::EndOfJob))
            .unwrap();
        let PrinterContent::Scs { pages, .. } = result.content else {
            panic!("expected SCS");
        };
        assert_eq!(pages[0].shifts.as_ref().unwrap()[0][0].width, expected);
    }
}
