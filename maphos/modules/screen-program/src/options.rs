//! The command line.
use alloc::format;
use alloc::string::String;
use ui::{Screen, Theme};

/// What a program with a screen is told when it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The folder of the instance.
    pub instance: String,
    /// Size, scale and colours.
    pub screen: Screen,
    /// Whether to show it in a window.
    pub window: bool,
}

impl Options {
    /// The words that are understood.
    pub const USAGE: &str = "--instance FOLDER [--size a30|modern|WIDTHxHEIGHT[@PERCENT]] [--theme light|dark] [--window]";

    /// Reads the words behind the name of the program. The error says what is wrong with them.
    pub fn read(words: &[String]) -> Result<Self, String> {
        let mut instance = None;
        let (mut size, mut theme) = (Screen::A30, Theme::LIGHT);
        let mut window = false;
        let mut words = words.iter();
        while let Some(option) = words.next() {
            if option == "--window" {
                window = true;
                continue;
            }
            let value = words
                .next()
                .ok_or_else(|| format!("{option} needs a value"));
            match option.as_str() {
                "--instance" => instance = Some(value?.clone()),
                "--size" => size = read_size(value?)?,
                "--theme" => {
                    theme = match value?.as_str() {
                        "light" => Theme::LIGHT,
                        "dark" => Theme::DARK,
                        other => return Err(format!("the theme is light or dark, not {other}")),
                    }
                }
                _ => return Err(format!("{option} is not an option")),
            }
        }
        let instance = instance.ok_or("--instance is missing")?;
        Ok(Self {
            instance,
            screen: size.theme(theme),
            window,
        })
    }
}

fn read_size(text: &str) -> Result<Screen, String> {
    match text {
        "a30" => return Ok(Screen::A30),
        "modern" => return Ok(Screen::MODERN),
        _ => {}
    }
    let wrong = || {
        let largest = Screen::LARGEST;
        format!(
            "a size is a30, modern or for example 540x1132@150, with at most {largest} pixels and 25 to 1000 %, not {text}"
        )
    };
    let number = |text: &str| text.parse::<u32>().map_err(|_| wrong());
    let (pixels, scale) = text
        .split_once('@')
        .map_or((text, None), |(pixels, scale)| (pixels, Some(scale)));
    let (width, height) = pixels.split_once('x').ok_or_else(wrong)?;
    let (width, height) = (number(width)?, number(height)?);
    let sides = 1..=Screen::LARGEST;
    if !sides.contains(&width) || !sides.contains(&height) {
        return Err(wrong());
    }
    let scale = match scale {
        Some(scale) => number(scale)?,
        // Phones are about 360 wide at 100 %, and so are both sizes with a name.
        None => (width * 100 / 360).clamp(25, 1000),
    };
    if !(25..=1000).contains(&scale) {
        return Err(wrong());
    }
    Ok(Screen {
        width,
        height,
        scale,
        ..Screen::A30
    })
}
