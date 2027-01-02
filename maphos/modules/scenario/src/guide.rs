//! What can be said, in words. For errors and for the help of `sim`.

/// One kind of command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    /// The word or words it begins with.
    pub begins: &'static str,
    /// What can be written. Large letters stand for something, `[ ]` can be left out, and `|` means one of them.
    pub how: &'static str,
    /// One that works.
    pub example: &'static str,
    /// What it does.
    pub does: &'static str,
}

const fn usage(
    begins: &'static str,
    how: &'static str,
    example: &'static str,
    does: &'static str,
) -> Usage {
    Usage {
        begins,
        how,
        example,
        does,
    }
}

/// The whole language.
pub const GUIDE: &[Usage] = &[
    usage(
        "call",
        "call from WHO",
        "call from mum",
        "Somebody calls the phone",
    ),
    usage(
        "text",
        "text from WHO TEXT",
        r#"text from dad "Kad būsi mājās?""#,
        "Somebody sends the phone a text",
    ),
    usage(
        "other",
        "other side [of WHO] answers|hangs up|loses line",
        "other side of mum hangs up",
        "The other end of a call does something. Needs WHO if there are several calls",
    ),
    usage(
        "battery",
        "battery 0..100",
        "battery 3",
        "Sets how full the battery is, in percent",
    ),
    usage(
        "charging",
        "charging on|off",
        "charging on",
        "Connects or removes the power",
    ),
    usage(
        "network",
        "network none|slow|good, or network 2g|3g|4g|5g 0..100",
        "network 4g 15",
        "Sets the telephone network, or its kind and its strength in percent",
    ),
    usage(
        "time",
        "time +LENGTH, or time skip LENGTH, or time [YEAR-MONTH-DAY] HOUR:MINUTE[:SECOND] [ZONE]",
        "time +1h30m",
        "With + lets time pass, and the phone can answer each thing that is due. With skip in one go, as if it had slept. Without, sets the clock, and no time passes",
    ),
    usage(
        "device",
        "device calls|texts|battery|network|time on|off",
        "device calls off",
        "Takes a device away, or gives it back",
    ),
    usage(
        "fault",
        "fault DEVICE|REQUEST fails|ignored|answer-lost [N times]",
        "fault call-start fails 2 times",
        "Makes what the phone asks of a device go wrong",
    ),
    usage("no", "no faults", "no faults", "Removes all faults"),
    usage(
        "situation",
        "situation",
        "situation",
        "Shows how everything in the made-up world is",
    ),
    usage(
        "tree",
        "tree [--json] [--style]",
        "tree --style",
        "Shows what is on the screen. --style adds the looks, and is always JSON",
    ),
    usage(
        "screenshot",
        "screenshot FILE",
        "screenshot now.png",
        "Writes a picture of the screen",
    ),
    usage(
        "tap",
        "tap [ROLE] LABEL, or tap X,Y",
        r#"tap "Answer""#,
        "Taps an element by its whole label, or a position in pixels from the top left",
    ),
    usage(
        "type",
        "type TEXT",
        r#"type "On my way""#,
        "Types into the field that is ready for it",
    ),
    usage(
        "press",
        "press power|enter|backspace|tab|back-tab|escape",
        "press power",
        "Presses the power button, or a key for what has the focus",
    ),
    usage(
        "expect",
        "expect WHAT",
        r#"expect "Answer" height >= 48"#,
        "Fails if it isn't so now",
    ),
    usage(
        "wait",
        "wait WHAT [within LENGTH]",
        r#"wait "Call ended" within 30s"#,
        "Lets time pass until it is so. Fails after 1 minute of made-up time, or after LENGTH",
    ),
    usage(
        "kill",
        "kill world|phone|screen|controls",
        "kill phone",
        "Ends a program at once, and waits until the others have noticed",
    ),
    usage(
        "restart",
        "restart world|phone|screen|controls",
        "restart phone",
        "Starts a program again, and kills it first if it still runs. The world begins anew",
    ),
    usage("log", "log", "log", "Shows what has happened so far"),
    usage(
        "controls",
        "controls tree|screenshot|tap|type|press|expect|wait ...",
        r#"controls tap "Anna calls""#,
        "The same, in the window with the controls instead of the phone",
    ),
];

/// What can stand behind `expect` and `wait`.
pub(crate) const WHAT: &str = "[ROLE] TEXT, not [ROLE] TEXT, on, off, rules, [ROLE] TEXT enabled|disabled|focused, or [ROLE] TEXT FIELD = VALUE";
pub(crate) const FIELDS: &str = "color, background, text_color, border_color, width, height, x, y, font_size, font_weight, radius, border_width, opacity, value, font";
