use crate::parser::Parameter;

use super::{Color, Style};

/// Consume extended color arguments as a unit so color components cannot
/// accidentally change bold, dim, or other flags (research F4).
pub(super) fn apply(mut style: Style, parameters: &[Parameter]) -> Style {
    if parameters.is_empty() {
        return Style::default();
    }

    let mut arguments = parameters.iter();
    while let Some(parameter) = arguments.next() {
        match parameter {
            Parameter::Group(parts) => {
                if let Some((role, color)) = grouped_color(parts) {
                    set_color(&mut style, role, color);
                }
            }
            Parameter::Value(Some(role @ (38 | 48))) => {
                if let Some(color) = following_color(&mut arguments) {
                    set_color(&mut style, *role, color);
                }
            }
            Parameter::Value(value) => set_attribute(&mut style, value.unwrap_or_default()),
        }
    }
    style
}

fn set_attribute(style: &mut Style, code: u16) {
    match code {
        0 => *style = Style::default(),
        1 => style.bold = true,
        2 => style.dim = true,
        3 => style.italic = true,
        4 => style.underline = true,
        5 | 6 => style.blink = true,
        7 => style.reverse = true,
        8 => style.hidden = true,
        9 => style.strike = true,
        21 => style.bold = false,
        22 => {
            style.bold = false;
            style.dim = false;
        }
        23 => style.italic = false,
        24 => style.underline = false,
        25 => style.blink = false,
        27 => style.reverse = false,
        28 => style.hidden = false,
        29 => style.strike = false,
        30..=37 => style.foreground = Color::Indexed((code - 30) as u8),
        39 => style.foreground = Color::Default,
        40..=47 => style.background = Color::Indexed((code - 40) as u8),
        49 => style.background = Color::Default,
        90..=97 => style.foreground = Color::Indexed((code - 82) as u8),
        100..=107 => style.background = Color::Indexed((code - 92) as u8),
        _ => {}
    }
}

fn set_color(style: &mut Style, role: u16, color: Color) {
    if role == 38 {
        style.foreground = color;
    } else {
        style.background = color;
    }
}

fn following_color<'a>(arguments: &mut impl Iterator<Item = &'a Parameter>) -> Option<Color> {
    let get = |parameter: Option<&Parameter>| match parameter {
        Some(Parameter::Value(value)) => *value,
        _ => None,
    };
    match get(arguments.next()) {
        Some(5) => get(arguments.next()).map(indexed),
        Some(2) => {
            let [red, green, blue] = std::array::from_fn(|_| get(arguments.next()));
            Some(rgb(red?, green?, blue?))
        }
        _ => None,
    }
}

fn grouped_color(parts: &[Option<u16>]) -> Option<(u16, Color)> {
    match *parts {
        [Some(role @ (38 | 48)), Some(5), Some(index)] => Some((role, indexed(index))),
        [Some(role @ (38 | 48)), Some(2), Some(r), Some(g), Some(b)]
        | [
            Some(role @ (38 | 48)),
            Some(2),
            _,
            Some(r),
            Some(g),
            Some(b),
        ] => Some((role, rgb(r, g, b))),
        _ => None,
    }
}

fn indexed(value: u16) -> Color {
    Color::Indexed(channel(value))
}

fn rgb(red: u16, green: u16, blue: u16) -> Color {
    Color::Rgb {
        red: channel(red),
        green: channel(green),
        blue: channel(blue),
    }
}

fn channel(value: u16) -> u8 {
    value.min(255) as u8
}
