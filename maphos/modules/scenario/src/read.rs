//! Text to commands. Errors are meant for somebody who can't ask back, such as a coding agent.
use crate::closest::meant;
use crate::command::{
    Act, Command, DEFAULT_WAIT, Deed, FAULTS, KEYS, KINDS, Line, PROGRAMS, REQUESTS, Window,
};
use crate::expect::{COMPARISONS, Check, Comparison, Expect, LENGTHS, PAINTS, Shade, WORDS};
use crate::find::Named;
use crate::guide::{FIELDS, GUIDE, Usage, WHAT};
use crate::times::{read_clock, read_span};
use crate::words::{Quoted, Word, from_shell, split};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use device_api::{Device, MAX_TEXT, Network, Percent};
use sim_api::{
    Color, Coverage, Fault, FaultOn, OtherSide, Role, SetClock, Target, Who, WorldCommand,
};

/// Something that can't be understood.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The number of its line, from 1. `None` if it isn't from a file.
    pub line: Option<usize>,
    /// What is wrong.
    pub wrong: String,
    /// What can be said instead.
    pub possible: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(line) = self.line {
            write!(f, "line {line}: ")?;
        }
        write!(f, "{}\n  possible: {}", self.wrong, self.possible)
    }
}

/// A whole file. Either all its commands, or everything that is wrong with it.
pub fn read(text: &str) -> Result<Vec<Line>, Vec<Problem>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (mut lines, mut problems) = (Vec::new(), Vec::new());
    for (n, line) in text.lines().enumerate() {
        match Command::from_line(line) {
            Ok(None) => {}
            Ok(Some(command)) => lines.push(Line {
                number: Some(n + 1),
                command,
            }),
            Err(problem) => problems.push(Problem {
                line: Some(n + 1),
                ..problem
            }),
        }
    }
    if problems.is_empty() {
        Ok(lines)
    } else {
        Err(problems)
    }
}

impl Command {
    /// A line of a file. `None` if it is empty or a comment.
    pub fn from_line(line: &str) -> Result<Option<Self>, Problem> {
        let words = split(line).map_err(|wrong| {
            // Even so, the first word may tell what was wanted.
            let begins = line.split_whitespace().next().unwrap_or("");
            problem(begins, Wrong::from(wrong))
        })?;
        if words.is_empty() {
            return Ok(None);
        }
        command(&words, false).map(Some)
    }

    /// The words after `sim`, as a shell hands them over. A shell takes quotes away, so a word that could be both is one of the
    /// language: `sim expect off` asks for the screen, and `sim expect '"off"'` for the text. A whole line in one word is fine
    /// too: `sim 'expect "Answer" height >= 48'`.
    pub fn from_shell(words: &[impl AsRef<str>]) -> Result<Self, Problem> {
        // One word is a whole line in quotes. A shell has changed nothing in it.
        let shell = words.len() > 1;
        let words = from_shell(words).map_err(|wrong| problem("", wrong.into()))?;
        command(&words, shell)
    }
}

/// What is wrong, and what is possible if the guide for the command isn't the best answer.
struct Wrong {
    wrong: String,
    possible: Option<String>,
}

impl From<String> for Wrong {
    fn from(wrong: String) -> Self {
        Self {
            wrong,
            possible: None,
        }
    }
}

fn wrong<T>(wrong: String, possible: impl Into<String>) -> Result<T, Wrong> {
    Err(Wrong {
        wrong,
        possible: Some(possible.into()),
    })
}

fn problem(begins: &str, wrong: Wrong) -> Problem {
    let how = |usage: &Usage| format!("{}. For example: {}", usage.how, usage.example);
    let usage = GUIDE.iter().find(|usage| usage.begins == begins);
    Problem {
        line: None,
        wrong: wrong.wrong,
        possible: wrong
            .possible
            .or_else(|| usage.map(how))
            .unwrap_or_else(all_commands),
    }
}

fn all_commands() -> String {
    let all: Vec<&str> = GUIDE.iter().map(|usage| usage.begins).collect();
    all.join(", ")
}

/// The words of a command that haven't been read yet.
struct Rest<'a> {
    words: &'a [Word],
    /// The last one that was read was a text without quotes, so the next one may belong to it.
    after_bare_text: bool,
    /// A shell has handed them over, and may have taken something away.
    shell: bool,
}

impl<'a> Rest<'a> {
    fn next(&mut self) -> Option<&'a Word> {
        let (first, rest) = self.words.split_first()?;
        self.words = rest;
        self.after_bare_text = false;
        Some(first)
    }

    /// The next one, whatever it is. `what` can follow "is missing".
    fn any(&mut self, what: &str) -> Result<&'a str, Wrong> {
        self.next()
            .map(|word| word.text.as_str())
            .ok_or_else(|| format!("{what} is missing at the end").into())
    }

    /// The same for a text, which can have several words if it is in quotes.
    fn text(&mut self, what: &str) -> Result<&'a str, Wrong> {
        let bare = self.words.first().is_some_and(|word| !word.quoted);
        let text = self.any(what)?;
        self.after_bare_text = bare;
        Ok(text)
    }

    /// The next one, if it is this word of the language.
    fn is(&mut self, word: &str) -> bool {
        let found = self
            .words
            .first()
            .is_some_and(|next| !next.quoted && next.text == word);
        if found {
            self.next();
        }
        found
    }

    /// The next one, which must be this word of the language.
    fn must(&mut self, word: &str) -> Result<(), Wrong> {
        if self.is(word) {
            return Ok(());
        }
        Err(match self.words.first() {
            Some(next) => format!("{} should be {word}", shown(next)),
            None => format!("{word} is missing at the end"),
        }
        .into())
    }

    /// The next one, which must be one of these.
    fn one_of<T: Clone>(&mut self, what: &str, of: &[(&'static str, T)]) -> Result<T, Wrong> {
        let next = self.next();
        let names = || of.iter().map(|(name, _)| *name);
        let listed = || names().collect::<Vec<_>>().join(", ");
        let Some(next) = next else {
            return wrong(format!("{what} is missing at the end"), listed());
        };
        let found = of.iter().find(|(name, _)| *name == next.text);
        match found.filter(|_| !next.quoted) {
            Some((_, value)) => Ok(value.clone()),
            None => wrong(no_such(what, next, names()), listed()),
        }
    }

    /// Nothing may be left.
    fn end(&self) -> Result<(), Wrong> {
        let Some(next) = self.words.first() else {
            return Ok(());
        };
        let hint = if next.text.starts_with('#') {
            ". A comment after a command needs a blank behind its #"
        } else if self.after_bare_text && !next.quoted {
            NEEDS_QUOTES
        } else {
            ""
        };
        Err(format!("{} is too much{hint}", shown(next)).into())
    }
}

const NEEDS_QUOTES: &str = ". A text of several words needs quotes";

/// A word as it was written.
fn shown(word: &Word) -> String {
    if word.quoted {
        format!("{}", Quoted(&word.text))
    } else {
        word.text.clone()
    }
}

fn no_such<'a>(what: &str, word: &Word, names: impl Iterator<Item = &'a str>) -> String {
    let hint = match meant(&word.text, names) {
        Some(name) if name == word.text => format!(". Write {name} without quotes"),
        Some(name) => format!(". Did you mean {name}?"),
        None => String::new(),
    };
    format!(
        "{} is no {}{hint}",
        shown(word),
        what.trim_start_matches("the ")
    )
}

fn command(words: &[Word], shell: bool) -> Result<Command, Problem> {
    let mut rest = Rest {
        words,
        after_bare_text: false,
        shell,
    };
    let begins = rest.next().filter(|word| !word.quoted);
    let begins = begins.map_or("", |word| word.text.as_str());
    let (begins, window) = if begins == "controls" {
        let next = rest.next().map_or("", |word| word.text.as_str());
        if !SCREEN.contains(&next) {
            let what = format!("controls needs a command for a screen, not {next:?}");
            return Err(problem("controls", what.into()));
        }
        (next, Window::Controls)
    } else {
        (begins, Window::Phone)
    };
    let command = if SCREEN.contains(&begins) {
        act(begins, &mut rest).map(|act| Command::Screen(window, act))
    } else {
        other(begins, &mut rest, words)
    };
    command
        .and_then(|command| rest.end().map(|()| command))
        .map_err(|wrong| problem(begins, wrong))
}

/// The commands for a screen, and so for both of them.
const SCREEN: [&str; 7] = [
    "tree",
    "screenshot",
    "tap",
    "type",
    "press",
    "expect",
    "wait",
];

const ON_OFF: [(&str, bool); 2] = [("on", true), ("off", false)];

fn other(begins: &str, rest: &mut Rest<'_>, words: &[Word]) -> Result<Command, Wrong> {
    Ok(Command::World(match begins {
        "call" => {
            rest.must("from")?;
            WorldCommand::CallFrom { who: who(rest)? }
        }
        "text" => {
            rest.must("from")?;
            let who = who(rest)?;
            let body = rest.text("the text")?;
            if body.is_empty() {
                return Err(String::from("the text is empty").into());
            }
            let length = body.chars().count();
            if length > MAX_TEXT {
                return wrong(
                    format!("the text has {length} letters"),
                    format!("at most {MAX_TEXT}"),
                );
            }
            WorldCommand::TextFrom {
                who,
                body: body.into(),
            }
        }
        "other" => {
            rest.must("side")?;
            let who = if rest.is("of") {
                Some(who(rest)?)
            } else {
                None
            };
            let does = [
                ("answers", OtherSide::Answers),
                ("hangs", OtherSide::HangsUp),
                ("loses", OtherSide::LosesLine),
            ];
            let does = rest.one_of("the deed", &does).map_err(|one| Wrong {
                possible: None,
                ..one
            })?;
            match does {
                OtherSide::Answers => {}
                OtherSide::HangsUp => rest.must("up")?,
                OtherSide::LosesLine => rest.must("line")?,
            }
            WorldCommand::OtherSide { who, does }
        }
        "battery" => WorldCommand::Battery {
            level: percent(rest)?,
        },
        "charging" => WorldCommand::Charging {
            on: rest.one_of("the state", &ON_OFF)?,
        },
        "network" => WorldCommand::Network(network(rest)?),
        "time" => time(rest)?,
        "device" => WorldCommand::Device {
            device: rest.one_of(
                "the device",
                &Device::ALL.map(|device| (device.name(), device)),
            )?,
            here: rest.one_of("the state", &ON_OFF)?,
        },
        "fault" => WorldCommand::Fault(fault(rest)?),
        "no" => {
            rest.must("faults")?;
            WorldCommand::NoFaults
        }
        "situation" => WorldCommand::Situation,
        "log" => return Ok(Command::Log),
        "kill" => {
            return Ok(Command::Program(
                Deed::Kill,
                rest.one_of("the program", &PROGRAMS)?,
            ));
        }
        "restart" => {
            let program = rest.one_of("the program", &PROGRAMS)?;
            return Ok(Command::Program(Deed::Restart, program));
        }
        _ => {
            let Some(first) = words.first() else {
                return Err(String::from("there is no command").into());
            };
            if let Some(why) = belongs_to_sim(first) {
                return Err(why.into());
            }
            let names = GUIDE.iter().map(|usage| usage.begins);
            return Err(no_such("command", first, names).into());
        }
    }))
}

/// Words that somebody knows from `sim`, or from elsewhere, but that no scenario has.
fn belongs_to_sim(word: &Word) -> Option<String> {
    let text = word.text.as_str();
    match text {
        _ if word.quoted => None,
        "stop" | "exit" | "quit" | "end" => Some(format!(
            "{text} is no command of a scenario. It ends by itself after its last line"
        )),
        "start" | "reset" | "play" | "record" | "shell" | "help" => Some(format!(
            "{text} is no command of a scenario, only of the program sim"
        )),
        "sim" => Some("here a command is written without sim in front".into()),
        _ => None,
    }
}

fn who(rest: &mut Rest<'_>) -> Result<Who, Wrong> {
    let word = rest.text("the name or number")?;
    if word.is_empty() {
        return Err(String::from("the name is empty").into());
    }
    Ok(Who::from_word(word))
}

fn percent(rest: &mut Rest<'_>) -> Result<Percent, Wrong> {
    let word = rest.any("the number")?;
    word.strip_suffix('%')
        .unwrap_or(word)
        .parse()
        .ok()
        .and_then(Percent::new)
        .ok_or_else(|| format!("{word} is no number from 0 to 100").into())
}

fn network(rest: &mut Rest<'_>) -> Result<Coverage, Wrong> {
    for (name, coverage) in [
        ("none", Coverage::None),
        ("slow", Coverage::Slow),
        ("good", Coverage::Good),
    ] {
        if rest.is(name) {
            return Ok(coverage);
        }
    }
    let kind = rest.one_of("the network", &KINDS).map_err(|one| Wrong {
        possible: None,
        ..one
    })?;
    let strength = percent(rest)?;
    Ok(Coverage::Exactly(Network::On { kind, strength }))
}

fn time(rest: &mut Rest<'_>) -> Result<WorldCommand, Wrong> {
    let first = rest.any("the time")?;
    if first == "skip" {
        let by = rest.any("the length of time")?;
        let by = read_span(by.strip_prefix('+').unwrap_or(by))?;
        return Ok(WorldCommand::TimeSkip { by });
    }
    if let Some(span) = first.strip_prefix('+') {
        return Ok(WorldCommand::TimeBy {
            by: read_span(span)?,
        });
    }
    if first.starts_with('-') {
        return Err(String::from("time can't go back").into());
    }
    if read_span(first).is_ok() {
        return wrong(
            format!("{first} could be a length or a time of day"),
            format!("time +{first} to let it pass, or time 14:30 to set the clock"),
        );
    }
    let mut words = Vec::from([first]);
    if first.contains('-') {
        words.push(rest.any("the time of day after the date")?);
        words.extend(rest.next().map(|word| word.text.as_str()));
    }
    let to: SetClock = read_clock(&words)?;
    Ok(WorldCommand::SetClock(to))
}

fn fault(rest: &mut Rest<'_>) -> Result<Fault, Wrong> {
    let devices = Device::ALL.map(|device| (device.name(), FaultOn::Device(device)));
    let requests = REQUESTS.map(|(name, kind)| (name, FaultOn::Request(kind)));
    let all: Vec<(&str, FaultOn)> = devices.into_iter().chain(requests).collect();
    let on = rest.one_of("the device or request", &all)?;
    let kind = rest.one_of("the fault", &FAULTS)?;
    let mut times = None;
    if let Some(word) = rest.next() {
        let number = word.text.parse();
        times = Some(number.map_err(|_| {
            format!(
                "{} is no number. How many times should it happen?",
                shown(word)
            )
        })?);
        if !rest.is("time") {
            rest.must("times")?;
        }
    }
    Ok(Fault { on, kind, times })
}

fn act(begins: &str, rest: &mut Rest<'_>) -> Result<Act, Wrong> {
    Ok(match begins {
        "tree" => {
            let (mut style, mut json) = (false, false);
            while !rest.words.is_empty() {
                if rest.is("--style") {
                    style = true;
                } else if rest.is("--json") {
                    json = true;
                } else {
                    break;
                }
            }
            Act::Tree { style, json }
        }
        "screenshot" => {
            let file = rest.text("the name of the file")?;
            if file.is_empty() || file.contains('\0') {
                return Err(String::from("no file can be called that").into());
            }
            Act::Screenshot { file: file.into() }
        }
        "tap" => {
            let position = rest.words.first().and_then(position);
            if let Some(position) = position {
                rest.next();
                return Ok(Act::Tap(position));
            }
            let role = role(rest, |_| false);
            let word = rest.text("the label or position")?;
            if word.is_empty() {
                return Err(String::from(
                    "the label is empty. What has none is tapped by its position",
                )
                .into());
            }
            let label = word.into();
            Act::Tap(match role {
                Some(role) => Target::WithRole { role, label },
                None => Target::Label(label),
            })
        }
        "type" => Act::Type {
            text: rest.text("the text")?.into(),
        },
        "press" => Act::Press(rest.one_of("the key", &KEYS)?),
        "expect" => Act::Expect(expect(rest, false)?),
        _ => {
            let what = expect(rest, true)?;
            let within = if rest.is("within") {
                read_span(rest.any("the length of time")?)?
            } else {
                DEFAULT_WAIT
            };
            Act::Wait { what, within }
        }
    })
}

fn position(word: &Word) -> Option<Target> {
    let (x, y) = word.text.split_once(',').filter(|_| !word.quoted)?;
    Some(Target::At {
        x: x.parse().ok()?,
        y: y.parse().ok()?,
    })
}

/// A role, if a label follows. Alone it is a label itself: `expect button` looks for the text "button". `goes_on` says which
/// words without quotes can follow a label.
fn role(rest: &mut Rest<'_>, goes_on: impl Fn(&str) -> bool) -> Option<Role> {
    let [first, next, ..] = rest.words else {
        return None;
    };
    if first.quoted || (!next.quoted && goes_on(&next.text)) {
        return None;
    }
    let role = crate::find::role(&first.text)?;
    rest.next();
    Some(role)
}

/// Everything behind `expect` and `wait`. Only behind `wait` it can go on with `within`.
fn expect(rest: &mut Rest<'_>, waiting: bool) -> Result<Expect, Wrong> {
    for (name, what) in [
        ("on", Expect::Lit(true)),
        ("off", Expect::Lit(false)),
        ("rules", Expect::Rules),
    ] {
        if rest.is(name) {
            return Ok(what);
        }
    }
    let there = !rest.is("not");
    let role = role(rest, |word| {
        let word = word.split(SIGNS).next().unwrap_or("").replace('-', "_");
        (waiting && word == "within") || states_and_fields().any(|name| name == word)
    });
    let Some(text) = rest.next() else {
        return wrong(String::from("what to look for is missing at the end"), WHAT);
    };
    let (label, quoted) = (text.text.clone(), text.quoted);
    if label.is_empty() {
        return wrong(String::from("the text is empty"), WHAT);
    }
    rest.after_bare_text = !quoted;
    let more = rest.words.first();
    let more = more.filter(|next| !(waiting && !next.quoted && next.text == "within"));
    if more.is_none() {
        let what = Named { role, label };
        return Ok(Expect::Text { what, there });
    }
    if !there {
        return wrong(
            String::from("not stands only before a single text"),
            "not [ROLE] TEXT, TEXT disabled, or TEXT FIELD != VALUE",
        );
    }
    let check = check(rest, waiting)?;
    let which = Named { role, label };
    Ok(Expect::Element { which, check })
}

/// What the comparisons are made of.
const SIGNS: [char; 4] = ['=', '!', '<', '>'];

/// Everything that can follow a label.
fn states_and_fields() -> impl Iterator<Item = &'static str> {
    let paints = PAINTS.iter().map(|(name, _)| *name);
    let lengths = LENGTHS.iter().map(|(name, _)| *name);
    let words = WORDS.iter().map(|(name, _)| *name);
    let states = ["enabled", "disabled", "focused"];
    paints.chain(lengths).chain(words).chain(states)
}

/// What an element should be like. Blanks around `>=` and the others can be left out.
fn check(rest: &mut Rest<'_>, waiting: bool) -> Result<Check, Wrong> {
    for (name, check) in [
        ("enabled", Check::Enabled),
        ("disabled", Check::Disabled),
        ("focused", Check::Focused),
    ] {
        if rest.is(name) {
            return Ok(check);
        }
    }
    let after_bare_text = rest.after_bare_text;
    let Some(first) = rest.next() else {
        return wrong(String::from("the field is missing at the end"), FIELDS);
    };
    let end = first.text.find(SIGNS).filter(|_| !first.quoted);
    let (name, glued) = first.text.split_at(end.unwrap_or(first.text.len()));
    // JSON has `_`, but nobody should have to care.
    let name = name.replace('-', "_");
    if first.quoted || states_and_fields().all(|one| one != name) {
        let word = Word {
            text: name,
            quoted: first.quoted,
        };
        let hint = if waiting { ", or within LENGTH" } else { "" };
        let possible = format!("enabled, disabled, focused, {FIELDS}{hint}");
        let seen = match word.text.as_str() {
            _ if word.quoted => None,
            "visible" | "shown" => Some("A text alone means already that it can be seen"),
            "hidden" | "invisible" => Some("For that, put not in front of the text"),
            _ => None,
        };
        if let Some(seen) = seen {
            return wrong(format!("{} is no field. {seen}", word.text), possible);
        }
        // `expect Call ended`
        let guess = meant(&word.text, states_and_fields()).is_some();
        let hint = if after_bare_text && !word.quoted && !guess {
            NEEDS_QUOTES
        } else {
            ""
        };
        let why = no_such("field", &word, states_and_fields());
        return wrong(format!("{why}{hint}"), possible);
    }

    let sign = if glued.is_empty() {
        rest.next().filter(|word| !word.quoted)
    } else {
        None
    };
    let signed = sign.map_or(glued, |word| word.text.as_str());
    // All of them, or `=>` would be taken for `=`, and `>` for the value.
    let end = signed.find(|c| !SIGNS.contains(&c));
    let (sign, glued) = signed.split_at(end.unwrap_or(signed.len()));
    let known = COMPARISONS.iter().find(|(name, _)| *name == sign);
    let Some((_, is)) = known.copied() else {
        let all = "=, !=, >=, <=, >, <";
        if !sign.is_empty() {
            let hint = match sign {
                "==" | "===" => ". Did you mean =?",
                "=>" => ". Did you mean >=?",
                "=<" => ". Did you mean <=?",
                "<>" | "=!" | "!==" => ". Did you mean !=?",
                _ => "",
            };
            return wrong(format!("{sign} is no comparison{hint}"), all);
        }
        let hint = if rest.shell {
            ". In a shell, put it in quotes, as > writes into a file there: '>='"
        } else {
            ""
        };
        return wrong(
            format!("{name} needs a comparison behind it"),
            format!("{all}{hint}"),
        );
    };
    let value = if glued.is_empty() {
        match rest.next() {
            Some(word) => word.text.as_str(),
            None => {
                return wrong(
                    format!("the value for {name} is missing at the end"),
                    values(&name),
                );
            }
        }
    } else {
        glued
    };
    let same = match is {
        Comparison::Equal => Some(true),
        Comparison::Different => Some(false),
        _ => None,
    };
    if let Some((_, of)) = LENGTHS.iter().find(|(one, _)| *one == name) {
        return match value.parse() {
            Ok(than) => Ok(Check::Number { of: *of, is, than }),
            Err(_) => wrong(format!("{value} is no whole number"), values(&name)),
        };
    }
    let Some(same) = same else {
        return wrong(
            format!("{name} is no number, so it can't be more or less"),
            "=, !=",
        );
    };
    if let Some((_, of)) = WORDS.iter().find(|(one, _)| *one == name) {
        let text = value.into();
        return Ok(Check::Words {
            of: *of,
            same,
            text,
        });
    }
    let of = PAINTS.iter().find(|(one, _)| *one == name);
    let of = of.map_or(crate::expect::Paints::Whole, |(_, of)| *of);
    let shade = match value.strip_prefix("theme.") {
        Some(name) if is_name(name) => Shade::Theme(name.into()),
        _ => match Color::from_hex(value) {
            Some(color) => Shade::Exactly(color),
            None => return wrong(format!("{value} is no colour"), values(&name)),
        },
    };
    Ok(Check::Paint { of, same, shade })
}

/// What a name in a theme can look like.
fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn values(field: &str) -> &'static str {
    if PAINTS.iter().any(|(name, _)| *name == field) {
        "a colour of the theme, such as theme.accept, or #rrggbb"
    } else if LENGTHS.iter().any(|(name, _)| *name == field) {
        "a whole number. Lengths are in pixels at 100 %, and opacity goes from 0 to 255"
    } else {
        "a text in quotes"
    }
}
