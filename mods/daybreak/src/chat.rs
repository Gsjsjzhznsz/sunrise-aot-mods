//! The world's time in front of chat messages. No game calls.
use crate::doc::Doc;
use crate::features::CHAT;
use mod_api::Text;
use mod_api::text::TextStyle;

/// Puts the world time at the start of `message` when Chat clock is on.
pub fn stamp(doc: &Doc, time: i64, message: &mut Text) {
    if !doc.on[CHAT] {
        return;
    }
    let h24 = doc.is(CHAT, "h24");
    let mut style = TextStyle::default();
    style.color = Some("gray".to_owned());
    let prefix = Text::literal(format!("[{}] ", crate::clock::clock(time, h24))).with_style(style);
    // An unstyled root keeps the prefix's grey from colouring the message itself.
    *message = Text::literal("").append(prefix).append(message.clone());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::CHAT;
    use mod_api::text::TextContent;

    #[test]
    fn chat_clock_off_leaves_messages_alone() {
        let mut message = Text::literal("hello");
        let before = message.clone();
        stamp(&Doc::default(), 6000, &mut message);
        assert_eq!(message, before);
    }

    #[test]
    fn chat_clock_adds_the_time_in_front() {
        let mut doc = Doc::default();
        doc.on[CHAT] = true;
        let original = Text::literal("hello").with_style({
            let mut s = TextStyle::default();
            s.bold = Some(true);
            s
        });
        let mut message = original.clone();
        stamp(&doc, 6000, &mut message);
        assert_eq!(message.content, TextContent::Literal(String::new()));
        assert_eq!(message.style.color, None, "the root is unstyled");
        assert_eq!(message.children.len(), 2);
        assert_eq!(message.children[0].content, TextContent::Literal("[12:00] ".into()));
        assert_eq!(message.children[0].style.color, Some("gray".to_owned()));
        assert_eq!(message.children[1], original, "the message is untouched");

        doc.val[CHAT][0] = 0;
        let mut message = original.clone();
        stamp(&doc, 6000, &mut message);
        assert_eq!(message.children[0].content, TextContent::Literal("[12:00 pm] ".into()));
        assert_eq!(message.children.last(), Some(&original));
        assert_eq!(message.children[0].style.color, Some("gray".to_owned()));
    }
}
