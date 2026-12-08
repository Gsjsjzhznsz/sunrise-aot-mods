//! Legacy Minecraft color-code parsing and number formatting.
//!
//! The original mod built text with `ComponentUtilsParser`, which accepts both `&`
//! and `§` codes. This module reproduces that parser as plain styled spans so it
//! can be unit tested without the game.

/// An RGB color from the 16 legacy Minecraft formatting codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// Style accumulated while walking a formatted string.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// `None` means the renderer's default text color.
    pub color: Option<Rgb>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub obfuscated: bool,
}

impl Style {
    fn apply(&mut self, formatting: Formatting) {
        match formatting {
            Formatting::Color(color) => self.color = Some(color),
            Formatting::Bold => self.bold = true,
            Formatting::Italic => self.italic = true,
            Formatting::Underline => self.underline = true,
            Formatting::Strikethrough => self.strikethrough = true,
            Formatting::Obfuscated => self.obfuscated = true,
            Formatting::Reset => *self = Self::default(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Formatting {
    Color(Rgb),
    Bold,
    Italic,
    Underline,
    Strikethrough,
    Obfuscated,
    Reset,
}

fn formatting_from_code(code: char) -> Option<Formatting> {
    let formatting = match code {
        '0' => Formatting::Color(Rgb(0x00, 0x00, 0x00)),
        '1' => Formatting::Color(Rgb(0x00, 0x00, 0xAA)),
        '2' => Formatting::Color(Rgb(0x00, 0xAA, 0x00)),
        '3' => Formatting::Color(Rgb(0x00, 0xAA, 0xAA)),
        '4' => Formatting::Color(Rgb(0xAA, 0x00, 0x00)),
        '5' => Formatting::Color(Rgb(0xAA, 0x00, 0xAA)),
        '6' => Formatting::Color(Rgb(0xFF, 0xAA, 0x00)),
        '7' => Formatting::Color(Rgb(0xAA, 0xAA, 0xAA)),
        '8' => Formatting::Color(Rgb(0x55, 0x55, 0x55)),
        '9' => Formatting::Color(Rgb(0x55, 0x55, 0xFF)),
        'a' => Formatting::Color(Rgb(0x55, 0xFF, 0x55)),
        'b' => Formatting::Color(Rgb(0x55, 0xFF, 0xFF)),
        'c' => Formatting::Color(Rgb(0xFF, 0x55, 0x55)),
        'd' => Formatting::Color(Rgb(0xFF, 0x55, 0xFF)),
        'e' => Formatting::Color(Rgb(0xFF, 0xFF, 0x55)),
        'f' => Formatting::Color(Rgb(0xFF, 0xFF, 0xFF)),
        'k' => Formatting::Obfuscated,
        'l' => Formatting::Bold,
        'm' => Formatting::Strikethrough,
        'n' => Formatting::Underline,
        'o' => Formatting::Italic,
        'r' => Formatting::Reset,
        _ => return None,
    };
    Some(formatting)
}

/// One contiguous run of text with a single style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyledSpan {
    pub text: String,
    pub style: Style,
}

/// Parses `&`/`§` codes into styled spans.
///
/// Unknown codes are dropped, `r` resets the style, and a trailing `§` is kept as
/// literal text, matching the original parser. There is no escaping mechanism and
/// no hex-color support.
pub fn parse_color_codes(input: &str) -> Vec<StyledSpan> {
    let normalized = input.replace('&', "§");
    let chars: Vec<char> = normalized.chars().collect();
    let mut spans = Vec::new();
    let mut pending = String::new();
    let mut style = Style::default();
    let mut index = 0;

    while index < chars.len() {
        if chars[index] == '§' && index + 1 < chars.len() {
            if !pending.is_empty() {
                spans.push(StyledSpan {
                    text: std::mem::take(&mut pending),
                    style,
                });
            }
            if let Some(formatting) = formatting_from_code(chars[index + 1]) {
                style.apply(formatting);
            }
            index += 2;
        } else {
            pending.push(chars[index]);
            index += 1;
        }
    }

    if !pending.is_empty() {
        spans.push(StyledSpan {
            text: pending,
            style,
        });
    }
    spans
}

/// Formats a positive amount with a fixed decimal point.
///
/// The Java original used `String.format`, whose separator could depend on the
/// JVM locale. This port deliberately always uses `.`.
pub fn format_amount(amount: f32, decimal_places: u32) -> String {
    format!("{:.*}", decimal_places as usize, amount)
}

/// Replaces every occurrence of `placeholder` in `template` with `value`.
pub fn fill_template(template: &str, placeholder: &str, value: &str) -> String {
    template.replace(placeholder, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ampersand_and_section_codes() {
        let red = Rgb(0xFF, 0x55, 0x55);
        let green = Rgb(0x55, 0xFF, 0x55);
        assert_eq!(
            parse_color_codes("&c-5.0"),
            vec![StyledSpan {
                text: "-5.0".to_owned(),
                style: Style {
                    color: Some(red),
                    ..Style::default()
                },
            }]
        );
        assert_eq!(
            parse_color_codes("§a+1.0"),
            vec![StyledSpan {
                text: "+1.0".to_owned(),
                style: Style {
                    color: Some(green),
                    ..Style::default()
                },
            }]
        );
    }

    #[test]
    fn format_codes_accumulate_and_reset_clears_them() {
        let spans = parse_color_codes("&c&l-5.0&r plain");
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].text, "-5.0");
        assert_eq!(spans[0].style.color, Some(Rgb(0xFF, 0x55, 0x55)));
        assert!(spans[0].style.bold);
        assert_eq!(spans[1].text, " plain");
        assert_eq!(spans[1].style, Style::default());
    }

    #[test]
    fn unknown_codes_are_dropped_and_trailing_section_is_literal() {
        let spans = parse_color_codes("§qhi§");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].text, "hi§");
        assert_eq!(spans[0].style, Style::default());
    }

    #[test]
    fn numbers_use_a_fixed_decimal_point() {
        assert_eq!(format_amount(1.0, 1), "1.0");
        assert_eq!(format_amount(1.0, 0), "1");
        assert_eq!(format_amount(1.0, 5), "1.00000");
    }

    #[test]
    fn templates_replace_every_placeholder() {
        assert_eq!(
            fill_template("&c-{dmg} {dmg}", "{dmg}", "2.0"),
            "&c-2.0 2.0"
        );
    }
}
