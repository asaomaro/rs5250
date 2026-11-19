//! Numeric fixtures from the two controlled ACS printer paths (native-tn5250-printer F3/F4/F9).
use std::num::NonZeroUsize;
use ts5250_tn5250::{
    WireLimits,
    printer::core::{
        PrinterCore, PrinterJobEnd, PrinterReady, PrinterRecordError, PrinterReply, PrinterStartup,
    },
    telnet::{engine::TelnetEngine, options::TelnetOptions},
};

const I901: [u8; 4] = [0xc9, 0xf9, 0xf0, 0xf1];
const I902: [u8; 4] = [0xc9, 0xf9, 0xf0, 0xf2];
const I906: [u8; 4] = [0xc9, 0xf9, 0xf0, 0xf6];
const DEVICE_BUSY: [u8; 4] = [0xf8, 0xf9, 0xf0, 0xf2];
const DEVICE: [u8; 4] = [0xd7, 0xd9, 0xe3, 0xf1];

fn gds(misc: u8, flag: u8, flag2: u8, opcode: u8, header: u8, payload: &[u8]) -> Vec<u8> {
    let mut record = vec![0; 6 + usize::from(header)];
    record.extend_from_slice(payload);
    let len = u16::try_from(record.len()).unwrap();
    record[..10].copy_from_slice(&[
        (len >> 8) as u8,
        len as u8,
        0x12,
        0xa0,
        misc,
        0,
        header,
        flag,
        flag2,
        opcode,
    ]);
    record
}

fn startup(header: u8, code: Option<[u8; 4]>) -> Vec<u8> {
    let mut record = gds(
        if code.is_some() { 0x90 } else { 0x80 },
        0,
        6,
        0,
        header,
        &[0x40; 62],
    );
    if let Some(code) = code {
        record[16..20].copy_from_slice(&code);
    }
    record[28..38].fill(0x40);
    record[28..32].copy_from_slice(&DEVICE);
    record
}

fn core(limit: usize) -> PrinterCore {
    PrinterCore::new(NonZeroUsize::new(limit).unwrap())
}

fn active(limit: usize) -> PrinterCore {
    let mut core = core(limit);
    assert!(
        core.apply_record(&startup(5, Some(I902)), false)
            .unwrap()
            .reply
            .is_none()
    );
    core
}

#[test]
fn printer_uses_fixed_startup_diagnostic_and_name_across_measured_header_widths() {
    for header in [4, 5, 6, 10] {
        for (code, status) in [
            (None, PrinterReady::Undiagnosed),
            (Some(I901), PrinterReady::FewerCapabilities),
            (Some(I902), PrinterReady::Confirmed),
        ] {
            let mut core = core(128);
            let reply = core.apply_record(&startup(header, code), false).unwrap();
            let claimed = reply.startup.unwrap();
            assert!(!format!("{claimed:?}").contains("PRT1"));
            let PrinterStartup::Ready {
                status: got,
                device,
            } = claimed
            else {
                panic!("expected ready");
            };
            assert_eq!(got, status);
            assert_eq!(String::from_utf16(&device).unwrap(), "PRT1");
            assert!(reply.job.is_none() && reply.reply.is_none());
        }
    }
}

#[test]
fn diagnostic_refusal_and_same_connection_device_alternative_never_admit_jobs() {
    use PrinterRecordError as E;
    let mut core = core(128);
    assert_eq!(
        core.apply_record(&startup(5, Some(I906)), true)
            .unwrap_err(),
        E::StartupRejected
    );
    assert_eq!(
        core.apply_record(&startup(5, Some(DEVICE_BUSY)), false)
            .unwrap_err(),
        E::DeviceInUse
    );
    let retry = core
        .apply_record(&startup(5, Some(DEVICE_BUSY)), true)
        .unwrap();
    assert!(matches!(
        retry.startup,
        Some(PrinterStartup::AwaitingDeviceRequest)
    ));
    assert!(retry.reply.is_none() && retry.job.is_none());
    let print = gds(0, 0, 0, 1, 4, &[0xc1]);
    assert_eq!(
        core.apply_record(&print, true).unwrap_err(),
        E::StartupRequired
    );
    let mut malformed = startup(5, Some(I902));
    malformed.truncate(37);
    malformed[1] = 37;
    assert_eq!(
        core.apply_record(&malformed, true).unwrap_err(),
        E::StartupShape
    );
    core.apply_record(&startup(5, Some(I902)), false).unwrap();
    assert_eq!(
        core.apply_record(&print, false).unwrap().reply,
        Some(PrinterReply::NoError)
    );
}

#[test]
fn logical_replies_produce_the_exact_acs_wire_with_telnet_eor() {
    let options = TelnetOptions::new("IBM-3812-1".encode_utf16().collect());
    let telnet = TelnetEngine::new(options, WireLimits::default()).unwrap();
    for (reply, opcode) in [
        (PrinterReply::NoError, 1),
        (PrinterReply::ClearProcessed, 2),
    ] {
        assert_eq!(
            telnet.send_record(reply.record()).unwrap(),
            [0, 10, 0x12, 0xa0, 1, 2, 4, 0, 0, opcode, 255, 239]
        );
    }
}

#[test]
fn clear_and_termination_priority_preserve_the_selected_response_without_mixing_jobs() {
    let mut core = active(128);
    let unknown = gds(0, 0, 0, 5, 4, &[0xfa]);
    let clear = gds(0, 0, 0, 2, 4, &[]);
    assert!(core.apply_record(&unknown, false).unwrap().reply.is_none());
    core.apply_record(&gds(0, 0, 0, 1, 10, &[0xc1]), false)
        .unwrap();
    assert_eq!(
        core.apply_record(&unknown, false).unwrap().reply,
        Some(PrinterReply::NoError)
    );
    let term = core
        .apply_record(&gds(0x40, 0, 0, 2, 4, &[0x09]), false)
        .unwrap();
    assert!(term.job.is_none());
    assert_eq!(term.reply, Some(PrinterReply::NoError));
    let result = core.apply_record(&clear, false).unwrap();
    assert_eq!(result.reply, Some(PrinterReply::ClearProcessed));
    let partial = result.job.unwrap();
    assert_eq!(partial.end(), PrinterJobEnd::Cleared);
    assert_eq!(partial.into_bytes(), [0xc1]);
    assert_eq!(
        core.apply_record(&unknown, false).unwrap().reply,
        Some(PrinterReply::ClearProcessed)
    );
    assert!(core.apply_record(&clear, false).unwrap().job.is_none());
}

#[test]
fn completing_a_job_requires_the_exact_flag_and_one_of_the_two_terminator_payloads() {
    let mut core = active(128);
    for end in [gds(0, 8, 0, 1, 10, &[]), gds(0, 8, 0, 1, 10, &[0])] {
        assert!(core.apply_record(&end, false).unwrap().job.is_none());
        for (flag, data) in [
            (0, &[0xc1, 0xc2][..]),
            (0x18, &[0x0c][..]),
            (0x18, &[0][..]),
            (8, &[0xc3][..]),
        ] {
            let result = core
                .apply_record(&gds(0, flag, 0, 1, 10, data), false)
                .unwrap();
            assert_eq!(result.reply, Some(PrinterReply::NoError));
            assert!(result.job.is_none());
        }
        let ended = core.apply_record(&end, false).unwrap();
        assert_eq!(ended.reply, Some(PrinterReply::NoError));
        let job = ended.job.unwrap();
        assert_eq!(job.end(), PrinterJobEnd::EndOfJob);
        assert_eq!(job.into_bytes(), [0xc1, 0xc2, 0x0c, 0, 0xc3]);
    }
}

#[test]
fn malformed_unsupported_and_oversize_records_leave_accepted_fragments_intact() {
    use PrinterRecordError as E;
    let mut core = active(5);
    for byte in [0xc1, 0xc2, 0xc3, 0xc4, 0xc5] {
        let data = gds(0, 0, 0, 1, 4, &[byte]);
        assert_eq!(
            core.apply_record(&data, false).unwrap().reply,
            Some(PrinterReply::NoError)
        );
    }
    assert_eq!(
        core.apply_record(&gds(0, 0, 0, 1, 4, &[0xc6]), false)
            .unwrap_err(),
        E::JobLimit
    );
    assert_eq!(
        core.apply_record(&gds(0, 0, 0x80, 1, 4, &[0xc7]), false)
            .unwrap_err(),
        E::UnsupportedParameters
    );
    let mut malformed = gds(0, 0, 0, 1, 4, &[0xc8]);
    malformed.pop();
    assert_eq!(core.apply_record(&malformed, false).unwrap_err(), E::Wire);
    let job = core
        .apply_record(&gds(0, 8, 0, 1, 4, &[]), false)
        .unwrap()
        .job
        .unwrap();
    let data = job.into_bytes();
    assert_eq!(data, [0xc1, 0xc2, 0xc3, 0xc4, 0xc5]);
    assert!(data.capacity() <= 5);
}
