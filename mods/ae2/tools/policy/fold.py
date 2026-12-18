"""Folds text to a plain a-z skeleton so a banned word matches whatever spelling, look-alike letters or separators hide it."""
import re
import unicodedata

CONFUSABLES = {
    "a": "\u0430\u0251\u03b1\u237a\u1d00",
    "b": "\u042c\u044c\u0185\u13cf\u1472",
    "c": "\u0441\u03f2\u1d04\u2ca5",
    "d": "\u0501\u13e7\u146f\u0257",
    "e": "\u0435\u04bd\u212e\u1d07\u2c89",
    "f": "\u03dd\u1e9d\uab35",
    "g": "\u0261\u0581\u1d83\u018d",
    "h": "\u04bb\u0570\u13c2",
    "i": "\u0456\u0131\u0269\u03b9\u04cf\u2373",
    "j": "\u0458\u03f3",
    "k": "\u043a\u03ba\u1d0b\u2c95",
    "l": "\u01c0\u05c0\u07ca\u2223",
    "m": "\u043c\u1d0d",
    "n": "\u0578\u057c\u043f\u1d28",
    "o": "\u043e\u03bf\u0585\u1d0f\u03c3\u0d20\u0b66\u09e6\u0ed0\u101d\u3007",
    "p": "\u0440\u03c1\u2374\u1d29\u2ca3",
    "q": "\u051b\u0566\u0563",
    "r": "\u0433\u1d26\u2c85\uab47",
    "s": "\u0455\ua731\u01bd\u10fd",
    "t": "\u0442\u1d1b\u03c4",
    "u": "\u03c5\u057d\u1d1c\u028b\ua79f",
    "v": "\u03bd\u0475\u1d20\u2228",
    "w": "\u051d\u0461\u1d21\u026f\u0bf0",
    "x": "\u0445\u03c7\u00d7\u2a2f\u166e",
    "y": "\u0443\u04af\u03b3\u028f\u10e7\u1eff",
    "z": "\u1d22\u13c3\u0225",
}
CONFUSABLE_MAP = {ord(ch): letter for letter, chars in CONFUSABLES.items() for ch in chars}
DIGIT_LOOKALIKES = {"o": "0", "l": "1|", "i": "1|!"}
INVISIBLE = {0x00AD, 0x034F, 0x115F, 0x1160, 0x17B4, 0x17B5, 0x180E, 0x3164, 0xFFA0}


def strip_invisible(text):
    return "".join(ch for ch in text if ord(ch) not in INVISIBLE and unicodedata.category(ch) != "Cf")


def fold(text):
    """Drops invisible characters and combining marks, applies NFKC and case folding, and maps look-alikes to Latin letters."""
    # Look-alikes map before and after NFKC and case folding, since both can turn one look-alike into another.
    text = strip_invisible(text).translate(CONFUSABLE_MAP)
    text = unicodedata.normalize("NFKD", unicodedata.normalize("NFKC", text).casefold())
    text = "".join(ch for ch in text if not unicodedata.combining(ch))
    return unicodedata.normalize("NFKC", text).casefold().translate(CONFUSABLE_MAP)


def word_pattern(word):
    """Matches the folded word with any run of non-letters between its letters."""
    letters = [ch for ch in fold(word) if "a" <= ch <= "z"]
    if not letters:
        raise ValueError("banned word has no a-z letters after folding")
    parts = ["[" + re.escape(ch + DIGIT_LOOKALIKES.get(ch, "")) + "]" for ch in letters]
    return re.compile("[^a-z]*".join(parts))


def find(patterns, text):
    """Returns the first banned-word match in the folded text, or None."""
    folded = fold(text)
    for pattern in patterns:
        match = pattern.search(folded)
        if match:
            return match
    return None
