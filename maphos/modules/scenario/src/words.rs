//! A line to words and back. What is in quotes is one word.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::iter::Peekable;
use core::str::Chars;

/// A word, and whether it was in quotes. Only without them it can be a word of the language, such as `off`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Word {
    pub text: String,
    pub quoted: bool,
}

/// What people and word processors use instead of `"`.
const OTHER_QUOTES: [char; 7] = ['\'', '„', '“', '”', '‘', '’', '«'];

/// Cuts a line into words. A comment begins with `#` at the start of the line, or with `#` and a blank after it. So
/// `#1a7f37` and `#31#` are words.
pub(crate) fn split(line: &str) -> Result<Vec<Word>, String> {
    let mut words = Vec::new();
    let mut rest = line.chars().peekable();
    loop {
        while rest.next_if(|c| c.is_whitespace()).is_some() {}
        let Some(&first) = rest.peek() else {
            return Ok(words);
        };
        if first == '"' {
            rest.next();
            let text = quoted(&mut rest)?;
            if rest.peek().is_some_and(|c| !c.is_whitespace()) {
                return Err(format!(
                    "a blank is missing after {}. To write a quote inside a text, put \\ in front: \\\"",
                    Quoted(&text)
                ));
            }
            words.push(Word { text, quoted: true });
            continue;
        }
        let mut text = String::new();
        while let Some(c) = rest.next_if(|c| !c.is_whitespace()) {
            text.push(c);
        }
        if first == '#' && (words.is_empty() || text == "#") {
            return Ok(words);
        }
        if OTHER_QUOTES.contains(&first) {
            return Err(format!(
                "{text} begins with {first}, but only \" is a quote"
            ));
        }
        if text.contains('"') {
            return Err(format!(
                "there is a quote in the middle of {text}. Put the whole text into quotes, and \\ in front of a quote inside"
            ));
        }
        words.push(Word {
            text,
            quoted: false,
        });
    }
}

/// The rest of a text, after its first quote.
fn quoted(rest: &mut Peekable<Chars<'_>>) -> Result<String, String> {
    let open = || String::from("the quote at the end of the text is missing");
    let mut text = String::new();
    loop {
        match rest.next().ok_or_else(open)? {
            '"' => return Ok(text),
            '\\' => match rest.next().ok_or_else(open)? {
                c @ ('"' | '\\') => text.push(c),
                'n' => text.push('\n'),
                'r' => text.push('\r'),
                't' => text.push('\t'),
                'u' => text.push(by_number(rest)?),
                other => {
                    return Err(format!(
                        "\\{other} means nothing. There are: \\\" \\\\ \\n \\r \\t \\u{{1f600}}"
                    ));
                }
            },
            c => text.push(c),
        }
    }
}

/// The rest of `\u{1f600}`, after the `u`.
fn by_number(rest: &mut Peekable<Chars<'_>>) -> Result<char, String> {
    let mut digits = String::new();
    let closed = rest.next_if_eq(&'{').is_some() && {
        while let Some(c) = rest.next_if(char::is_ascii_hexdigit) {
            digits.push(c);
        }
        rest.next_if_eq(&'}').is_some()
    };
    let number = u32::from_str_radix(&digits, 16).ok();
    number
        .filter(|_| closed)
        .and_then(char::from_u32)
        .ok_or_else(|| "\\u needs the number of a letter, such as \\u{1f600}".into())
}

/// Words as a shell hands them over, without the quotes that the shell has taken away. Somebody who wants to say that a
/// word is a text and not `off` keeps a pair of them: `'"off"'`.
pub(crate) fn from_shell(words: &[impl AsRef<str>]) -> Result<Vec<Word>, String> {
    let words = || words.iter().map(AsRef::as_ref);
    if words().count() == 1 && words().any(|word| word.contains(char::is_whitespace)) {
        return split(words().next().unwrap_or(""));
    }
    Ok(words()
        .map(|word| {
            if word.starts_with('"')
                && let Ok([Word { text, quoted: true }]) = split(word).as_deref()
            {
                return Word {
                    text: text.clone(),
                    quoted: true,
                };
            }
            Word {
                text: word.into(),
                quoted: word.is_empty() || word.contains(char::is_whitespace),
            }
        })
        .collect())
}

/// A text in quotes, so that [`split`] gives it back.
pub(crate) struct Quoted<'a>(pub &'a str);

impl fmt::Display for Quoted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("\"")?;
        for c in self.0.chars() {
            match c {
                '"' => f.write_str("\\\"")?,
                '\\' => f.write_str("\\\\")?,
                '\n' => f.write_str("\\n")?,
                '\r' => f.write_str("\\r")?,
                '\t' => f.write_str("\\t")?,
                c if c.is_control() => write!(f, "\\u{{{:x}}}", u32::from(c))?,
                c => write!(f, "{c}")?,
            }
        }
        f.write_str("\"")
    }
}

/// A text that can't be mistaken for anything else, such as a name: with quotes only if it needs them.
pub(crate) struct Plain<'a>(pub &'a str);

impl fmt::Display for Plain<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let needs = self.0.is_empty()
            || self.0.starts_with('#')
            || self.0.starts_with(OTHER_QUOTES)
            || self
                .0
                .contains(|c: char| c.is_whitespace() || c.is_control() || c == '"');
        if needs {
            write!(f, "{}", Quoted(self.0))
        } else {
            f.write_str(self.0)
        }
    }
}
