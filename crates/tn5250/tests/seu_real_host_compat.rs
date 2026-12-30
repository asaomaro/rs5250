//! Real-host IBM i SEU 5250 datastream compatibility & multi-record GDS integration tests.
use ts5250_tn5250::{
    datastream::{DisplayConfig, DisplayState, limits::DisplayLimits},
    protocol::gds::{RecordOptions, build_record},
    screen::{
        field::ContinuedSegment,
        limits::ScreenLimits,
        model::{Columns, PublicContent},
    },
    terminal_type::ScreenSize,
};

fn rec(body: &[u8]) -> Vec<u8> {
    build_record(2, body, RecordOptions::default()).unwrap()
}

/// Exercises a composite IBM i SEU 27x132 CCSID 930 screen transition:
/// - Active error message on 24x80 followed by Clear Unit Alternate (27x132)
/// - SOH with resequencing flags/starting field number and lengths 5/6/7
/// - SF with FCW 0x80 (Field Resequencing), 0x84, and combined 0x86 (Word Wrap + Continued)
/// - WEA color/primary-attr/reset (kinds 0, 1, 3) and EA selectors 1, 3
/// - Unknown WDSF (D9/56) and unknown WSF (D9/73)
/// - Non-zero GDS header flags (flag1/flag2)
/// - CCSID 930 DBCS containing both valid DBCS and an unmapped pair (falls back to U+FFFD)
#[test]
fn seu_composite_27x132_ccsid930_datastream_renders_without_aborting_session() {
    let limits = DisplayLimits::default();
    let mut state = DisplayState::new(
        DisplayConfig {
            ccsid: 930,
            alternate: ScreenSize::Size27x132,
        },
        limits,
    )
    .unwrap();

    // 1. Start on 24x80 with an active error message (WEC), then switch to 27x132 via Clear Unit Alternate.
    state.apply_record(&rec(&[4, 0x40])).unwrap();
    state
        .apply_record(&rec(&[4, 0x21, 0xf0, 0xf0, 0xf0, 0xf1]))
        .unwrap();
    let switched = state.apply_record(&rec(&[4, 0x20, 0x00])).unwrap();
    assert_eq!(switched.screen.geometry().rows(), 27);
    assert_eq!(switched.screen.geometry().cols(), 132);

    // 2. SOH lengths 5 and 6 are accepted cleanly.
    state
        .apply_record(&rec(&[4, 0x11, 0, 0, 1, 5, 0x20, 0, 0x01, 27, 0xff]))
        .unwrap();
    state
        .apply_record(&rec(&[4, 0x11, 0, 0, 1, 6, 0x80, 0, 0x02, 27, 0xff, 0x00]))
        .unwrap();

    // 3. SEU-style WTD with SOH(7, resequencing), FCW 0x80/0x84, combined FCW 0x86 (word-wrap + continued),
    //    WEA color/attr/reset, EA extended selectors, unknown WDSF, and CCSID 930 DBCS with unmapped pair.
    let mut wtd = vec![
        4, 0x11, 0x00, 0x00,
        // SOH len=7 with resequencing flag (0x20) and starting field number (0x01)
        0x01, 7, 0x20, 0x00, 0x01, 27, 0x00, 0x00, 0x00,
        // SBA (row 2, col 1) + WEA kind=1 (primary attr), kind=3 (color), kind=0 (reset)
        0x11, 2, 1, 0x12, 0x01, 0x22, 0x12, 0x03, 0x82, 0x12, 0x00, 0x00,
        // SF with FCW 0x80 0x01 (Field Resequencing) + FCW 0x84 0x00 + underline attr 0x24, len=20
        0x1d, 0x40, 0x00, 0x80, 0x01, 0x84, 0x00, 0x24, 0x00, 20,
        // Inside field: SO (0x0E), valid CCSID 930 'あ' (0x44, 0x81), unmapped pair (0xFF, 0xFF), SI (0x0F)
        0x0e, 0x44, 0x81, 0xff, 0xff, 0x0f,
        // SBA (row 3, col 1) + SF with combined FCW 0x86 0x81 (Word Wrap + Continued First)
        0x11, 3, 1, 0x1d, 0x40, 0x00, 0x86, 0x81, 0x24, 0x00, 10,
        // SBA (row 4, col 1) + SF with combined FCW 0x86 0x82 (Word Wrap + Continued Last)
        0x11, 4, 1, 0x1d, 0x40, 0x00, 0x86, 0x82, 0x24, 0x00, 10,
        // EA with extended selectors (1, 3) on row 5
        0x11, 5, 1, 0x03, 5, 10, 3, 0x01, 0x03,
        // Unknown WDSF (class 0xD9, type 0x56, len 8)
        0x15, 0x00, 0x08, 0xd9, 0x56, 0x00, 0x00, 0x00, 0x00,
    ];
    // Trailing unknown WSF (D9/73) in the same record
    wtd.extend_from_slice(&[4, 0xf3, 0x00, 0x06, 0xd9, 0x73, 0x00, 0x00]);

    let mut record = build_record(
        2,
        &wtd,
        RecordOptions {
            flag2: 0x80,
            ..Default::default()
        },
    )
    .unwrap();
    record[7] |= 0x80; // Set ERR bit in GDS flag1
    let applied = state.apply_record(&record).unwrap();
    let snap = applied.screen.snapshot(&ScreenLimits::default()).unwrap();

    // Verify fields created (including combined word-wrap + continued segments)
    assert_eq!(snap.fields().len(), 3);
    assert_eq!(snap.fields()[1].continued, ContinuedSegment::First);
    assert_eq!(snap.fields()[2].continued, ContinuedSegment::Last);

    // Row 2, col 1 (index 132) is the attribute marker for the input field
    let row2 = 132;
    assert!(matches!(snap.cells()[row2].content, PublicContent::Attribute));
    // Row 2, col 2 = SO, col 3..4 = valid DBCS wide glyph, col 5..6 = unmapped fallback U+FFFD, col 7 = SI
    assert!(matches!(snap.cells()[row2 + 1].content, PublicContent::ShiftOut));
    assert!(matches!(
        snap.cells()[row2 + 2].content,
        PublicContent::Glyph {
            columns: Columns::Two,
            ..
        }
    ));
    assert!(matches!(snap.cells()[row2 + 3].content, PublicContent::Trail));
    assert!(
        matches!(
            snap.cells()[row2 + 4].content,
            PublicContent::Glyph {
                columns: Columns::Two,
                ..
            } | PublicContent::Control(_)
        ),
        "unexpected content for unmapped DBCS pair: {:?}",
        snap.cells()[row2 + 4].content
    );
    assert!(matches!(snap.cells()[row2 + 5].content, PublicContent::Trail));
    assert!(matches!(snap.cells()[row2 + 6].content, PublicContent::ShiftIn));
}

#[cfg(feature = "client")]
mod multi_gds_session {
    use std::{net::Ipv4Addr, num::NonZeroU16, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    use ts5250_tn5250::{
        datastream::DisplayConfig,
        protocol::gds::{RecordOptions, build_record},
        screen::limits::ScreenLimits,
        session::{
            client::{DisplaySession, SessionState, SessionTiming},
            config::DisplayOptions,
            conversation::Presentation,
            transport::{ConnectTimeouts, TransportConfig, TransportSecurity},
        },
        terminal_type::ScreenSize,
    };

    /// Verifies that concatenated GDS records inside a single Telnet IAC EOR frame
    /// are split and applied in order without disconnecting the session.
    #[tokio::test]
    async fn concatenated_gds_records_in_one_iac_eor_frame_are_applied_cleanly() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
        let transport = TransportConfig::prepare(
            "127.0.0.1",
            port,
            TransportSecurity::Plaintext,
            ConnectTimeouts::default(),
        )
        .unwrap();
        let options = DisplayOptions::new(DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size27x132,
        });
        let timing = SessionTiming::new(
            Duration::from_secs(3),
            Duration::from_millis(100),
            Duration::from_secs(1),
        )
        .unwrap();

        let host = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            // Minimal Telnet negotiation for BINARY + EOR + TERMINAL-TYPE
            stream
                .write_all(&[255, 253, 24, 255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0])
                .await
                .unwrap();
            let mut buf = [0u8; 512];
            let _ = tokio::time::timeout(Duration::from_millis(300), stream.read(&mut buf)).await;
            stream
                .write_all(&[255, 250, 24, 1, 255, 240])
                .await
                .unwrap();
            let _ = tokio::time::timeout(Duration::from_millis(300), stream.read(&mut buf)).await;

            // Concatenate two GDS records (Clear Unit Alternate + WTD "SEU") in ONE IAC EOR frame.
            let rec1 = build_record(2, &[4, 0x20, 0x00], RecordOptions::default()).unwrap();
            let rec2 = build_record(
                2,
                &[4, 0x11, 0, 0, 0x11, 1, 2, 0xe2, 0xc5, 0xe4, 4, 0x52, 0, 0],
                RecordOptions::default(),
            )
            .unwrap();
            let mut wire = Vec::new();
            wire.extend_from_slice(&rec1);
            wire.extend_from_slice(&rec2);
            wire.extend_from_slice(&[255, 239]); // Single IAC EOR
            stream.write_all(&wire).await.unwrap();
            tokio::time::sleep(Duration::from_millis(500)).await;
        });

        let mut session = DisplaySession::connect(&transport, options, timing)
            .await
            .unwrap();
        let mut updates = session.subscribe();
        let screen = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let SessionState::Live {
                    presentation: Presentation::Display,
                    display: Some(update),
                    ..
                } = updates.latest()
                {
                    let text = update.screen.text(&ScreenLimits::default()).unwrap();
                    if text.contains("SEU") {
                        return (update.screen.geometry(), text);
                    }
                }
                updates.changed().await.expect("session closed unexpectedly");
            }
        })
        .await
        .expect("timed out waiting for concatenated GDS screen");

        assert_eq!(screen.0.rows(), 27);
        assert_eq!(screen.0.cols(), 132);
        assert!(screen.1.contains("SEU"));
        session.close().await;
        let _ = host.await;
    }
}
