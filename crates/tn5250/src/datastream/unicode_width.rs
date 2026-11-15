//! Canonical wire-u16 width facts from ACS CodePage::IsDBCSChar/wtwidth, research F20.
//! Numeric intervals were observed by PS writing and an independent direct kernel across three CCSIDs.
const WIDE: &[(u16, u16)] = &[
    (1664, 1664),
    (1690, 1694),
    (1697, 1704),
    (1740, 1742),
    (1744, 1747),
    (1757, 1758),
    (1786, 1787),
    (2309, 2310),
    (2314, 2361),
    (2384, 2384),
    (2392, 2401),
    (3586, 3587),
    (3590, 3590),
    (3594, 3597),
    (3601, 3603),
    (3663, 3675),
    (3680, 3680),
    (3713, 3759),
    (3762, 3763),
    (3773, 3773),
    (3777, 3777),
    (3782, 3782),
    (3792, 3805),
    (3840, 3863),
    (3866, 3876),
    (3894, 3894),
    (3896, 3896),
    (3898, 3901),
    (3904, 3946),
    (3973, 3973),
    (3990, 3990),
    (4014, 4016),
    (4024, 4024),
    (4026, 4047),
    (4352, 4607),
    (6144, 6399),
    (8228, 8228),
    (8230, 8230),
    (8413, 8413),
    (8451, 8451),
    (8457, 8457),
    (8459, 8459),
    (8464, 8464),
    (8466, 8466),
    (8470, 8470),
    (8475, 8475),
    (8544, 8555),
    (8560, 8569),
    (9216, 9223),
    (9232, 9240),
    (9242, 9243),
    (9249, 9249),
    (9312, 9450),
    (9632, 9711),
    (9728, 10071),
    (10077, 10239),
    (11776, 59654),
    (59658, 59732),
    (59734, 59734),
    (59737, 59737),
    (59739, 59739),
    (59743, 59746),
    (59750, 59750),
    (59763, 59764),
    (59798, 59798),
    (59801, 59801),
    (59803, 59803),
    (59807, 59810),
    (59814, 59814),
    (59827, 59828),
    (59834, 59839),
    (59846, 59988),
    (59990, 59990),
    (59993, 59993),
    (59995, 59995),
    (59999, 60002),
    (60006, 60006),
    (60019, 60020),
    (60025, 60052),
    (60054, 60054),
    (60057, 60057),
    (60059, 60059),
    (60063, 60066),
    (60070, 60070),
    (60083, 60084),
    (60089, 60159),
    (60672, 61440),
    (61443, 63231),
    (63247, 63247),
    (63259, 63260),
    (63262, 63600),
    (63604, 63607),
    (63619, 63619),
    (63638, 63638),
    (63741, 64256),
    (64259, 64287),
    (64338, 64339),
    (64342, 64343),
    (64346, 64347),
    (64350, 64351),
    (64354, 64355),
    (64358, 64359),
    (64362, 64363),
    (64366, 64367),
    (64430, 64430),
    (64432, 64432),
    (64484, 64485),
    (64490, 64509),
    (64512, 64602),
    (64605, 64605),
    (64612, 64715),
    (64717, 64728),
    (64730, 64753),
    (64757, 64827),
    (64832, 65135),
    (65280, 65376),
    (65440, 65511),
    (65534, 65535),
];
/// Private wire units have canonical physical width even when they are not valid public Unicode scalars.
pub(super) fn count(unit: u16) -> usize {
    let mut low = 0;
    let mut high = WIDE.len();
    while low < high {
        let middle = low + (high - low) / 2;
        let (start, end) = WIDE[middle];
        if unit < start {
            high = middle;
        } else if unit > end {
            low = middle + 1;
        } else {
            return 2;
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Exhaustive numeric tests include lone surrogate units without turning them into public strings.
    #[test]
    fn all_units_match_each_saved_canonical_width_route() {
        let rows: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/data/display-unicode-width.json"))
                .unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 3);
        for row in rows.as_array().unwrap() {
            let ranges = row["wideRanges"].as_array().unwrap();
            assert_eq!(ranges.len(), 118);
            let mut wide = 0;
            for unit in 0..=u16::MAX {
                let expected = ranges.iter().any(|r| {
                    u64::from(unit) >= r[0].as_u64().unwrap()
                        && u64::from(unit) <= r[1].as_u64().unwrap()
                });
                assert_eq!(
                    count(unit),
                    if expected { 2 } else { 1 },
                    "{} {unit}",
                    row["ccsid"]
                );
                wide += usize::from(expected);
            }
            assert_eq!(wide, 54089);
        }
    }
}
