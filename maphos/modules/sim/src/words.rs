//! The words behind `sim`. Most of them belong to `scenario`.
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use scenario::{Command, GUIDE, Problem, Program, Usage, meant};
use serde::{Deserialize, Serialize};

/// What is wanted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Show what can be said.
    Help,
    /// Start an instance.
    Start(Options),
    /// End it.
    Stop,
    /// Delete the data of the phone.
    Reset,
    /// Play these files.
    Play(Vec<String>),
    /// Write down what is done, into this file.
    Record(String),
    /// End that.
    StopRecording,
    /// Everything that a scenario can do too.
    Do(Command),
}

/// How to start.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Options {
    /// Without windows.
    pub headless: bool,
    /// As `screen-program` reads it. `None` if nothing was said.
    pub size: Option<String>,
    /// The same.
    pub theme: Option<String>,
    /// Whether the time follows the laptop's clock. `None` if nothing was said.
    pub real_clock: Option<bool>,
    /// How many minutes the laptop's clock is ahead of UTC. Only for a clock that follows it.
    pub utc_offset: Option<i16>,
}

impl Options {
    /// The words for one of the programs, behind `--instance FOLDER`.
    pub fn words(&self, program: Program) -> Vec<String> {
        let mut words: Vec<String> = Vec::new();
        let mut add = |option: &str, value: &str| words.extend([option.into(), value.into()]);
        match program {
            Program::World => {
                // In a window somebody watches, and wants to see the seconds pass.
                let real = self.real_clock.unwrap_or(!self.headless);
                add("--clock", if real { "real" } else { "manual" });
                if let Some(minutes) = self.utc_offset.filter(|_| real) {
                    add("--utc-offset", &minutes.to_string());
                }
            }
            Program::Phone => {}
            Program::Screen | Program::Controls => {
                // The size is that of the phone.
                let size = self.size.as_ref().filter(|_| program == Program::Screen);
                for (option, value) in [("--size", size), ("--theme", self.theme.as_ref())] {
                    if let Some(value) = value {
                        add(option, value);
                    }
                }
                if !self.headless {
                    words.push("--window".into());
                }
            }
        }
        words
    }
}

/// The words that only `sim` has.
const OWN: [Usage; 6] = [
    Usage {
        begins: "start",
        how: "start [--headless] [--size a30|modern|WIDTHxHEIGHT[@PERCENT]] [--theme light|dark] [--clock manual|real] [--utc-offset MINUTES]",
        example: "start --headless",
        does: "Starts the world, the phone, its screen and the controls, in two windows or without any. With the clock `manual`, which it is without windows, time passes only by command",
    },
    Usage {
        begins: "stop",
        how: "stop",
        example: "stop",
        does: "Ends them. The phone's data stays",
    },
    Usage {
        begins: "reset",
        how: "reset",
        example: "reset",
        does: "Deletes the phone's data, and starts the phone again if it runs",
    },
    Usage {
        begins: "play",
        how: "play FILE...",
        example: "play maphos/scenarios/anna.scenario",
        does: "Plays scenarios, each on a new phone of its own. Nothing has to be started before",
    },
    Usage {
        begins: "record",
        how: "record FILE, or record --stop",
        example: "record build/maphos/mine.scenario",
        does: "Writes down what is done from now on, as a scenario. Goes on until Ctrl-C or record --stop",
    },
    Usage {
        begins: "help",
        how: "help",
        example: "help",
        does: "Shows this",
    },
];

/// Everything that can be said.
pub fn help() -> String {
    let mut text = String::new();
    let mut add = |usage: &Usage| {
        text.push_str(&format!("{}\n    {}", usage.how, usage.does));
        if usage.example != usage.how {
            text.push_str(&format!(". For example: {}", usage.example));
        }
        text.push('\n');
    };
    OWN.iter().for_each(&mut add);
    GUIDE.iter().for_each(&mut add);
    text
}

/// Reads the words behind `sim`, as a shell hands them over.
pub fn read(words: &[String]) -> Result<Request, Problem> {
    let first = words.first().map_or("help", String::as_str);
    let rest = words.get(1..).unwrap_or(&[]);
    let own = OWN.iter().find(|usage| usage.begins == first);
    let nothing_more = |request| match rest.first() {
        None => Ok(request),
        Some(more) => Err(format!("{more} is too much")),
    };
    let read = match first {
        "help" | "--help" | "-h" => Ok(Request::Help),
        "start" => options(rest).map(Request::Start),
        "stop" => nothing_more(Request::Stop),
        "reset" => nothing_more(Request::Reset),
        "play" => files(rest).map(Request::Play),
        "record" => match rest {
            [] => Err("the name of the file is missing".into()),
            [word] if word == "--stop" => Ok(Request::StopRecording),
            [file] if file.starts_with('-') || file.is_empty() => {
                Err(format!("no file can be called {file:?}"))
            }
            [file] => Ok(Request::Record(file.clone())),
            [_, more, ..] => Err(format!("{more} is too much")),
        },
        _ => return command(words, first),
    };
    read.map_err(|wrong| Problem {
        line: None,
        wrong,
        possible: own.map_or_else(String::new, |usage| {
            format!("{}. For example: {}", usage.how, usage.example)
        }),
    })
}

fn command(words: &[String], first: &str) -> Result<Request, Problem> {
    // A whole line can be one word, so what it begins with isn't the whole word.
    let begins = first.split_whitespace().next().unwrap_or("");
    let known = || OWN.iter().chain(GUIDE).map(|usage| usage.begins);
    if known().any(|one| one == begins) {
        return Command::from_shell(words).map(Request::Do);
    }
    let hint =
        meant(begins, known()).map_or_else(String::new, |one| format!(". Did you mean {one}?"));
    let known: Vec<&str> = known().collect();
    Err(Problem {
        line: None,
        wrong: format!("{begins:?} is no command{hint}"),
        possible: known.join(", "),
    })
}

fn options(words: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut words = words.iter();
    while let Some(option) = words.next() {
        if option == "--headless" {
            options.headless = true;
            continue;
        }
        if !matches!(
            option.as_str(),
            "--size" | "--theme" | "--clock" | "--utc-offset"
        ) {
            return Err(format!("{option} is not an option"));
        }
        let value = words
            .next()
            .ok_or_else(|| format!("{option} needs a value"))?;
        match (option.as_str(), value.as_str()) {
            ("--clock", "manual") => options.real_clock = Some(false),
            ("--clock", "real") => options.real_clock = Some(true),
            ("--clock", other) => return Err(format!("the clock is manual or real, not {other}")),
            ("--utc-offset", minutes) => {
                let minutes = minutes.parse::<i16>().ok();
                let minutes = minutes.filter(|n| (-14 * 60..=14 * 60).contains(n));
                let wrong = "--utc-offset is a number of minutes, at most 14 hours";
                options.utc_offset = Some(minutes.ok_or(wrong)?);
            }
            // The screen would refuse it too, but after everything was started.
            (option, value) => {
                let words = ["--instance", "x", option, value].map(ToString::to_string);
                screen_program::Options::read(&words)?;
                let place = if option == "--size" {
                    &mut options.size
                } else {
                    &mut options.theme
                };
                *place = Some(value.into());
            }
        }
    }
    Ok(options)
}

fn files(words: &[String]) -> Result<Vec<String>, String> {
    match words
        .iter()
        .find(|word| word.starts_with('-') || word.is_empty())
    {
        Some(word) => Err(format!("no file can be called {word:?}")),
        None if words.is_empty() => Err("the files are missing".into()),
        None => Ok(words.to_vec()),
    }
}
