//! Query Reply advertises the capabilities of this presentation space.
//! Shapes and order are based on ACS QueryReplyObject and the encounters in F4.

use crate::{geometry::Dimensions, screen::Screen};

use super::structured::{QueryRequest, QuerySelection};

const SUMMARY: u8 = 0x80;
const USABLE_AREA: u8 = 0x81;
const ALPHANUMERIC_PARTITIONS: u8 = 0x84;
const CHARACTER_SETS: u8 = 0x85;
const COLOR: u8 = 0x86;
const HIGHLIGHTING: u8 = 0x87;
const REPLY_MODES: u8 = 0x88;
const DBCS_ASIA: u8 = 0x91;
const IMPLICIT_PARTITION: u8 = 0xa6;

pub(super) fn build(screen: &Screen, request: QueryRequest, extended: bool) -> Vec<u8> {
    reply(
        screen,
        request,
        extended,
        &[
            USABLE_AREA,
            ALPHANUMERIC_PARTITIONS,
            CHARACTER_SETS,
            COLOR,
            HIGHLIGHTING,
            REPLY_MODES,
            DBCS_ASIA,
            IMPLICIT_PARTITION,
            SUMMARY,
        ],
        SummaryOrder::Sorted,
    )
}

/// ACS answers a plain Read Modified with a capability reply while a Query is
/// pending. The same implemented descriptors follow the legacy wire order.
pub(super) fn resend(screen: &Screen, extended: bool) -> Vec<u8> {
    reply(
        screen,
        QueryRequest::All,
        extended,
        &[
            USABLE_AREA,
            IMPLICIT_PARTITION,
            COLOR,
            HIGHLIGHTING,
            REPLY_MODES,
            CHARACTER_SETS,
            DBCS_ASIA,
            SUMMARY,
        ],
        SummaryOrder::Wire,
    )
}

enum SummaryOrder {
    Sorted,
    Wire,
}

fn reply(
    screen: &Screen,
    request: QueryRequest,
    extended: bool,
    advertised: &[u8],
    summary_order: SummaryOrder,
) -> Vec<u8> {
    let dbcs = screen.dbcs_enabled();
    let available: Vec<_> = advertised
        .iter()
        .copied()
        .filter(|&code| match code {
            COLOR | HIGHLIGHTING | REPLY_MODES => extended,
            DBCS_ASIA => dbcs,
            _ => true,
        })
        .collect();

    let mut bytes = vec![0x88];
    let alternate = screen.alternate_dimensions();
    let cell_size = if dbcs { [10, 19] } else { [6, 12] };
    for &code in &available {
        if let QueryRequest::List {
            selection: QuerySelection::Listed,
            ref codes,
        } = request
            && !codes.contains(&code)
        {
            continue;
        }
        let body = match code {
            USABLE_AREA => usable_area(alternate, cell_size),
            ALPHANUMERIC_PARTITIONS => {
                let [high, low] = alternate.cells().to_be_bytes();
                vec![0, high, low, 0]
            }
            CHARACTER_SETS => character_sets(screen.ccsid(), dbcs, cell_size),
            COLOR => colors(),
            HIGHLIGHTING => vec![4, 0, 0xf0, 0xf1, 0xf1, 0xf2, 0xf2, 0xf4, 0xf4],
            REPLY_MODES => vec![0, 1, 2],
            DBCS_ASIA => vec![0, 3, 1, 0x80, 3, 2, 1],
            IMPLICIT_PARTITION => implicit_partition(alternate),
            SUMMARY => {
                let mut codes = vec![SUMMARY];
                codes.extend(available.iter().copied().filter(|&id| id != SUMMARY));
                if matches!(summary_order, SummaryOrder::Sorted) {
                    codes.sort_unstable();
                }
                codes
            }
            _ => unreachable!("the advertised query codes have a descriptor"),
        };
        field(&mut bytes, code, &body);
    }
    if bytes.len() == 1 {
        field(&mut bytes, 0xff, &[]);
    }
    bytes
}

fn field(bytes: &mut Vec<u8>, code: u8, body: &[u8]) {
    let length = u16::try_from(body.len() + 4).expect("query descriptor size");
    bytes.extend(length.to_be_bytes());
    bytes.extend([0x81, code]);
    bytes.extend(body);
}

fn usable_area(alternate: Dimensions, cell_size: [u8; 2]) -> Vec<u8> {
    let mut bytes = vec![1, 0]; // 12- or 14-bit addressing
    dimensions(&mut bytes, alternate);
    bytes.push(0); // Unit for the cell dimensions is inches.
    for _ in 0..2 {
        bytes.extend(1_u16.to_be_bytes());
        bytes.extend(96_u16.to_be_bytes());
    }
    bytes.extend(cell_size);
    bytes.extend(alternate.cells().to_be_bytes());
    bytes
}

fn implicit_partition(alternate: Dimensions) -> Vec<u8> {
    let mut bytes = vec![0, 0, 11, 1, 0];
    dimensions(&mut bytes, Dimensions::PRIMARY);
    dimensions(&mut bytes, alternate);
    bytes
}

fn dimensions(bytes: &mut Vec<u8>, size: Dimensions) {
    bytes.extend(size.columns().to_be_bytes());
    bytes.extend(size.rows().to_be_bytes());
}

fn colors() -> Vec<u8> {
    let mut bytes = vec![0, 8, 0, 0xf4];
    for color in 0xf1..=0xf7 {
        bytes.extend([color, color]);
    }
    bytes
}

fn character_sets(ccsid: u32, dbcs: bool, [width, height]: [u8; 2]) -> Vec<u8> {
    let (sbcs_set, sbcs_page) = match ccsid {
        37 => (697, 37),
        273 => (697, 273),
        290 => (332, 290),
        930 => (1172, 290),
        939 | 1027 => (1172, 1027),
        1399 => (0xffff, 1027),
        _ => unreachable!("the core accepts only its installed code pages"),
    };
    let mut bytes = vec![if dbcs { 0x8e } else { 0x82 }, 0, width, height];
    bytes.extend([0, 0, 0, 0, if dbcs { 11 } else { 7 }]);
    charset_descriptor(
        &mut bytes,
        [0, 0, 0],
        dbcs.then_some([0; 4]),
        [sbcs_set, sbcs_page],
    );
    if dbcs {
        let (range_end, set) = if ccsid == 1399 {
            (0xfe, 0xffff)
        } else {
            (0x7f, 370)
        };
        charset_descriptor(
            &mut bytes,
            [0x80, 0x20, 0xf8],
            Some([width * 2, height, 0x41, range_end]),
            [set, 300],
        );
    }
    charset_descriptor(&mut bytes, [1, 0, 0xf1], dbcs.then_some([0; 4]), [963, 310]);
    bytes
}

fn charset_descriptor(
    bytes: &mut Vec<u8>,
    attributes: [u8; 3],
    double: Option<[u8; 4]>,
    ids: [u16; 2],
) {
    bytes.extend(attributes);
    if let Some(extension) = double {
        bytes.extend(extension);
    }
    for id in ids {
        bytes.extend(id.to_be_bytes());
    }
}
