//! Native credential contracts use synthetic numeric expectations, never an installed provider or live host.
use serde_json::Value;
use ts5250_hostserver::{
    auth::{
        AdditionalFactor, Credentials, Password, PasswordLevel, Seed, Substitute, UserId,
        password_substitute,
    },
    error::{Error, ErrorKind},
};

fn reject<T>(result: Result<T, Error>, kind: ErrorKind) {
    match result {
        Err(error) => assert_eq!(error.kind(), kind),
        Ok(_) => panic!("invalid credential accepted"),
    }
}
fn credentials(user: &str, password: &str) -> Credentials {
    Credentials::new(
        UserId::new(user).unwrap(),
        Password::new(password.to_owned()).unwrap(),
    )
}
fn seeds() -> (Seed, Seed) {
    (
        Seed::new([1, 2, 3, 4, 5, 6, 7, 8]),
        Seed::new([8, 7, 6, 5, 4, 3, 2, 1]),
    )
}
fn units(value: &Value) -> Vec<u16> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
        .collect()
}
fn bytes(value: &Value) -> Vec<u8> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
        .collect()
}

#[test]
fn public_user_preparation_matches_the_observed_bmp_scalar_set_and_wire_values() {
    let data: Value = serde_json::from_str(include_str!("data/acs-user-preparation.json")).unwrap();
    let accepted = data["accepted"].as_array().unwrap();
    assert_eq!(accepted.len(), 115);
    let mut expected = vec![None; 65536];
    for row in accepted {
        expected[row["input_unit"].as_u64().unwrap() as usize] = Some(row);
    }
    let mut admitted = 0;
    let mut tested = 0;
    for (unit, row) in expected.into_iter().enumerate() {
        let Some(scalar) = char::from_u32(unit as u32) else {
            continue;
        };
        tested += 1;
        match (UserId::new(&scalar.to_string()), row) {
            (Ok(user), Some(row)) => {
                admitted += 1;
                assert!(
                    user.expose_normalized()
                        .encode_utf16()
                        .eq(units(&row["normalized_units"])),
                    "normalized unit={unit}"
                );
                assert!(
                    user.expose_wire().as_slice() == bytes(&row["wire_bytes"]),
                    "wire unit={unit}"
                );
            }
            (Err(error), None) => assert_eq!(error.kind(), ErrorKind::InvalidUserId, "unit={unit}"),
            _ => panic!("user admission mismatch unit={unit}"),
        }
    }
    assert_eq!((tested, admitted), (63488, 115));
    assert_eq!(data["rejected"].as_u64().unwrap(), 65421);
}

#[test]
fn user_bounds_apply_before_and_after_expanding_uppercase_and_digit_prefix() {
    for invalid in [
        "",
        "1234567890",
        "ABCDEFGHIJK",
        "ßßßßßß",
        "ßßßßßA",
        "😀😀😀😀😀😀",
        " USER",
        "USER ",
        "漢",
    ] {
        reject(UserId::new(invalid), ErrorKind::InvalidUserId);
    }
    let user = UserId::new("123456789").unwrap();
    assert!(user.expose_normalized() == "Q123456789");
    assert!(UserId::new("ßßßßß").unwrap().expose_normalized() == "SSSSSSSSSS");
    assert!(UserId::new("straße").unwrap().expose_normalized() == "STRASSE");
    let national = UserId::new("£USER").unwrap();
    assert!(national.expose_normalized() == "£USER");
    assert_eq!(national.expose_wire()[0], 0x7b);
}

#[test]
fn password_and_factor_boundaries_measure_utf16_units_and_utf8_bytes_separately() {
    assert!(Password::new(String::new()).is_ok());
    assert!(Password::new("\0".to_owned()).is_ok());
    assert!(Password::new("A".repeat(128)).is_ok());
    reject(Password::new("A".repeat(129)), ErrorKind::InvalidPassword);
    assert!(Password::new("😀".repeat(64)).is_ok());
    reject(Password::new("😀".repeat(65)), ErrorKind::InvalidPassword);
    reject(
        AdditionalFactor::new(String::new()),
        ErrorKind::InvalidFactor,
    );
    let exact = AdditionalFactor::new("😀".repeat(1024)).unwrap();
    assert_eq!(exact.expose().len(), 4096);
    reject(
        AdditionalFactor::new(format!("{}A", "😀".repeat(1024))),
        ErrorKind::InvalidFactor,
    );
    assert!(AdditionalFactor::new(" ".to_owned()).is_ok());
}

#[test]
fn password_level_and_substitute_width_are_closed_domains() {
    for number in 0u8..=255 {
        if number > 4 {
            reject(PasswordLevel::try_from(number), ErrorKind::UnsupportedLevel);
            continue;
        }
        let level = PasswordLevel::try_from(number).unwrap();
        assert_eq!(level.number(), number);
        let expected = match number {
            0 | 1 => 8,
            2 | 3 => 20,
            _ => 64,
        };
        assert_eq!(level.substitute_len(), expected);
        for length in 0..=65 {
            let result = Substitute::from_bytes(level, vec![0x5a; length]);
            if length == expected {
                let value = result.unwrap();
                assert_eq!(value.level(), level);
                assert_eq!(value.expose().len(), length);
            } else {
                reject(result, ErrorKind::InvalidSubstitute);
            }
        }
    }
}

#[test]
fn all_validated_owners_have_fixed_redacted_formatting() {
    let user = UserId::new("CANARY").unwrap();
    let password = Password::new("SYNTHETIC_PRIVATE_PASSWORD".to_owned()).unwrap();
    let seed = Seed::new([83, 69, 67, 82, 69, 84, 33, 33]);
    let factor = AdditionalFactor::new("SYNTHETIC_PRIVATE_FACTOR".to_owned()).unwrap();
    let substitute =
        Substitute::from_bytes(PasswordLevel::Level0, vec![83, 69, 67, 82, 69, 84, 33, 33])
            .unwrap();
    for (debug, display, name) in [
        (format!("{user:?}"), format!("{user}"), "UserId"),
        (format!("{password:?}"), format!("{password}"), "Password"),
        (format!("{seed:?}"), format!("{seed}"), "Seed"),
        (
            format!("{factor:?}"),
            format!("{factor}"),
            "AdditionalFactor",
        ),
        (
            format!("{substitute:?}"),
            format!("{substitute}"),
            "Substitute",
        ),
    ] {
        assert_eq!(debug, format!("{name} {{ redacted }}"));
        assert_eq!(display, debug);
    }
    let credentials = Credentials::new(user, password);
    assert!(credentials.user_id().expose_normalized() == "CANARY");
    assert_eq!(format!("{credentials:?}"), "Credentials { redacted }");
    assert_eq!(format!("{credentials}"), "Credentials { redacted }");
    assert!(seed.expose() == b"SECRET!!");
}

#[test]
fn password_level_rules_do_not_share_trimming_uppercase_or_user_alias_semantics() {
    let (client, server) = seeds();
    for level in [
        PasswordLevel::Level2,
        PasswordLevel::Level3,
        PasswordLevel::Level4,
    ] {
        for password in ["", "*abc"] {
            reject(
                password_substitute(&credentials("USER", password), level, &client, &server),
                ErrorKind::InvalidPassword,
            );
        }
    }
    for level in [PasswordLevel::Level2, PasswordLevel::Level3] {
        for password in [" ", "\0", "\u{3000}", " \0\u{3000}"] {
            reject(
                password_substitute(&credentials("USER", password), level, &client, &server),
                ErrorKind::InvalidPassword,
            );
        }
        let plain =
            password_substitute(&credentials("USER", "xy"), level, &client, &server).unwrap();
        for password in ["xy ", "xy\0", "xy\u{3000}"] {
            let trimmed =
                password_substitute(&credentials("USER", password), level, &client, &server)
                    .unwrap();
            assert!(plain.expose() == trimmed.expose());
        }
        reject(
            password_substitute(&credentials("!", "valid"), level, &client, &server),
            ErrorKind::InvalidUserId,
        );
        let a =
            password_substitute(&credentials("#USER", "valid"), level, &client, &server).unwrap();
        let b =
            password_substitute(&credentials("£USER", "valid"), level, &client, &server).unwrap();
        assert!(a.expose() == b.expose());
    }
    let a = password_substitute(
        &credentials("#USER", "valid"),
        PasswordLevel::Level4,
        &client,
        &server,
    )
    .unwrap();
    let b = password_substitute(
        &credentials("£USER", "valid"),
        PasswordLevel::Level4,
        &client,
        &server,
    )
    .unwrap();
    assert!(a.expose() != b.expose());
    assert!(
        password_substitute(
            &credentials("!", "valid"),
            PasswordLevel::Level4,
            &client,
            &server
        )
        .is_ok()
    );
    assert!(
        password_substitute(
            &credentials("USER", " "),
            PasswordLevel::Level4,
            &client,
            &server
        )
        .is_ok()
    );
    reject(
        password_substitute(
            &credentials("USER", "ß"),
            PasswordLevel::Level0,
            &client,
            &server,
        ),
        ErrorKind::InvalidPassword,
    );
    reject(
        password_substitute(
            &credentials("USER", "1234567890"),
            PasswordLevel::Level0,
            &client,
            &server,
        ),
        ErrorKind::InvalidPassword,
    );
}

#[test]
fn observed_authentication_matrix_preserves_results_and_explicit_native_rejections() {
    let rows: Value = serde_json::from_str(include_str!("data/acs-authentication.json")).unwrap();
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 765);
    let (client, server) = seeds();
    let mut matched = 0;
    let mut rejected_user = 0;
    let mut rejected_password = 0;
    let mut rejected_source_trim = 0;
    for (index, row) in rows.iter().enumerate() {
        let user_text = String::from_utf16(&units(&row["user_units"])).unwrap();
        let password_text = String::from_utf16(&units(&row["password_units"])).unwrap();
        let user = UserId::new(&user_text);
        // This independent admission policy rejects the source's post-Q truncation and original eleven-unit input.
        if user_text == "1234567890" || user_text == "ABCDEFGHIJK" {
            reject(user, ErrorKind::InvalidUserId);
            rejected_user += 1;
            continue;
        }
        let user = user.unwrap();
        assert!(
            user.expose_normalized()
                .encode_utf16()
                .eq(units(&row["normalized_user_units"])),
            "normalized row={index}"
        );
        let credentials = Credentials::new(user, Password::new(password_text).unwrap());
        let level =
            PasswordLevel::try_from(u8::try_from(row["level"].as_u64().unwrap()).unwrap()).unwrap();
        let result = password_substitute(&credentials, level, &client, &server);
        if row["exception"].is_null() {
            let result = result.unwrap();
            assert!(
                result.expose() == bytes(&row["substitute"]),
                "substitute row={index}"
            );
            assert!(
                credentials.user_id().expose_wire().as_slice() == bytes(&row["user_bytes"]),
                "wire row={index}"
            );
            matched += 1;
        } else {
            reject(result, ErrorKind::InvalidPassword);
            match row["exception"].as_str().unwrap() {
                "AS400SecurityException" => rejected_password += 1,
                "ArrayIndexOutOfBoundsException" => rejected_source_trim += 1,
                _ => panic!("unexpected source category row={index}"),
            }
        }
    }
    assert_eq!(
        (
            matched,
            rejected_user,
            rejected_password,
            rejected_source_trim
        ),
        (357, 170, 210, 28)
    );
}

#[test]
fn independent_password_boundaries_preserve_exact_trim_and_long_utf8_hmac_inputs() {
    let rows: Value = serde_json::from_str(include_str!("data/acs-auth-boundaries.json")).unwrap();
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 600);
    let (client, server) = seeds();
    let mut matched = 0;
    let mut rejected_user = 0;
    let mut rejected_length = 0;
    let mut rejected_des = 0;
    for (index, row) in rows.iter().enumerate() {
        let user_units = units(&row["user_units"]);
        let password_units = units(&row["password_units"]);
        let user_text = String::from_utf16(&user_units).unwrap();
        let password_text = String::from_utf16(&password_units).unwrap();
        // Admission is an independent known set, never inferred from the native constructor's result.
        let valid_user = matches!(user_text.as_str(), "USER" | "ßßßßß" | "İ");
        let user = UserId::new(&user_text);
        if !valid_user {
            reject(user, ErrorKind::InvalidUserId);
            rejected_user += 1;
            continue;
        }
        let user = user.unwrap();
        let password = Password::new(password_text);
        if password_units.len() > 128 {
            reject(password, ErrorKind::InvalidPassword);
            rejected_length += 1;
            continue;
        }
        let credentials = Credentials::new(user, password.unwrap());
        let level =
            PasswordLevel::try_from(u8::try_from(row["level"].as_u64().unwrap()).unwrap()).unwrap();
        let result = password_substitute(&credentials, level, &client, &server);
        if row["exception"].is_null() {
            let result = result.unwrap();
            assert!(
                result.expose() == bytes(&row["substitute"]),
                "boundary substitute row={index}"
            );
            assert!(
                credentials.user_id().expose_wire().as_slice() == bytes(&row["user_bytes"]),
                "boundary wire row={index}"
            );
            matched += 1;
        } else {
            assert_eq!(
                row["exception"].as_str(),
                Some("AS400SecurityException"),
                "boundary category row={index}"
            );
            assert!(level.number() <= 1, "boundary level row={index}");
            reject(result, ErrorKind::InvalidPassword);
            rejected_des += 1;
        }
    }
    assert_eq!(
        (matched, rejected_user, rejected_length, rejected_des),
        (168, 300, 30, 102)
    );
}
