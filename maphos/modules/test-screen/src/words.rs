//! Everything that is said in words, and how times are written.
use alloc::format;
use alloc::string::String;
use device_api::{Battery, DateTime, Device, EndReason, Error, Network, NetworkKind};
use phone_api::{
    Action, Ask, EndedCall, MessageState, Presence, Problem, Refused, ShownState, Snapshot, Why,
};

/// As `00:10`, or `1:00:10` from an hour on.
pub fn length(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

/// With the day, so that it can't be taken for the clock.
pub fn moment(time: &DateTime) -> String {
    format!(
        "{}-{:02}-{:02} {:02}:{:02}",
        time.year, time.month, time.day, time.hour, time.minute
    )
}

fn device(device: Device) -> &'static str {
    match device {
        Device::Calls => "Calls",
        Device::Texts => "Texts",
        Device::Battery => "Battery",
        Device::Network => "Network",
        Device::Time => "Clock",
    }
}

/// Such as `Calls missing`. `None` if the device works.
pub fn absent(shown: &Snapshot, which: Device) -> Option<String> {
    let how = match shown.devices.get(which) {
        Presence::Here => return None,
        Presence::Asking => "starting",
        Presence::Missing => "missing",
        Presence::Gone => "gone",
    };
    Some(format!("{} {how}", device(which)))
}

/// What is shown in place of a value that isn't there.
fn unknown(shown: &Snapshot, which: Device) -> String {
    absent(shown, which).unwrap_or_else(|| format!("{} unknown", device(which)))
}

pub fn clock(shown: &Snapshot) -> String {
    let clock = shown.clock.as_ref();
    clock.map_or_else(
        || unknown(shown, Device::Time),
        |clock| format!("{:02}:{:02}", clock.hour, clock.minute),
    )
}

pub fn battery(shown: &Snapshot) -> String {
    shown.battery.map_or_else(
        || unknown(shown, Device::Battery),
        |Battery { level, .. }| format!("{} %", level.get()),
    )
}

pub fn network(shown: &Snapshot) -> String {
    match shown.network {
        None => unknown(shown, Device::Network),
        Some(Network::None) => "No network".into(),
        Some(Network::On { kind, strength }) => {
            let kind = match kind {
                NetworkKind::G2 => "2G",
                NetworkKind::G3 => "3G",
                NetworkKind::G4 => "4G",
                NetworkKind::G5 => "5G",
            };
            format!("{kind} {} %", strength.get())
        }
    }
}

/// How far a call is, without its length.
pub fn state(state: ShownState, alone: bool) -> &'static str {
    match state {
        ShownState::Starting => "Calling",
        ShownState::RingingThere => "Ringing there",
        ShownState::RingingHere if alone => "Ringing here",
        ShownState::RingingHere => "Waiting",
        ShownState::Active { .. } => "Active",
        ShownState::OnHold { .. } => "On hold",
    }
}

pub fn reason(call: &EndedCall) -> &'static str {
    match call.reason {
        Some(EndReason::HungUpHere) => "Hung up here",
        Some(EndReason::HungUpThere) => "Hung up there",
        Some(EndReason::Busy) => "Busy",
        Some(EndReason::NoAnswer) => "No answer",
        Some(EndReason::Refused) => "Refused",
        Some(EndReason::NoNetwork) => "No network",
        Some(EndReason::Failed) => "Failed",
        Some(EndReason::LineLost) => "Line lost",
        None => "Reason unknown",
    }
}

pub fn message(state: MessageState) -> &'static str {
    match state {
        MessageState::Received => "Received",
        MessageState::Sending => "Sending",
        MessageState::Sent => "Sent",
        MessageState::Delivered => "Delivered",
        MessageState::Failed => "Failed",
        MessageState::Unknown => "Perhaps sent",
    }
}

fn action(action: Action) -> &'static str {
    match action {
        Action::Dial => "Calling",
        Action::Answer => "Answering",
        Action::HangUp => "Hanging up",
        Action::Hold => "Holding",
        Action::Resume => "Resuming",
        Action::Tone => "The tone",
        Action::SendText => "Sending the text",
        Action::Store => "Keeping the texts",
    }
}

pub fn problem(problem: &Problem) -> String {
    let why = match problem.why {
        Why::Device(Error::Missing) => "there is no such device",
        Why::Device(Error::Unknown) => "it is gone already",
        Why::Device(Error::NotNow) => "not possible now",
        Why::Device(Error::TooManyCalls) => "too many calls",
        Why::Device(Error::NoNetwork) => "no network",
        Why::Device(Error::BadText) => "the text is empty or too long",
        Why::Device(Error::Failed) => "it failed",
        Why::NoAnswer => "the device didn't answer",
        Why::Gone => "the device went away",
        Why::Disk => "the disk can't be written",
    };
    format!("{} didn't work: {why}", action(problem.action))
}

fn asked(ask: &Ask) -> &'static str {
    match ask {
        Ask::Dial { .. } => action(Action::Dial),
        Ask::Answer { .. } => action(Action::Answer),
        Ask::HangUp { .. } => action(Action::HangUp),
        Ask::Hold { .. } => action(Action::Hold),
        Ask::Resume { .. } => action(Action::Resume),
        Ask::Tone { .. } => action(Action::Tone),
        Ask::SendText { .. } | Ask::SendAgain { .. } => action(Action::SendText),
        Ask::TurnOff => "Turning off",
        Ask::TurnOn => "Turning on",
        Ask::MarkRead { .. } => "Marking the texts as read",
        Ask::DismissEnded { .. } | Ask::DismissProblem { .. } => "Closing that",
    }
}

/// What to say when the phone refuses something. `None` if there is nothing to say, as it was over already.
pub fn refused(ask: &Ask, why: Refused) -> Option<String> {
    let over = match ask {
        Ask::MarkRead { .. }
        | Ask::DismissEnded { .. }
        | Ask::DismissProblem { .. }
        | Ask::TurnOn => true,
        Ask::HangUp { .. } => why == Refused::Unknown,
        _ => false,
    };
    (!over).then(|| format!("{} didn't work: {why}", asked(ask)))
}

/// What to say when no answer will come, as one of the two can't read the other.
pub fn unanswered(ask: &Ask) -> String {
    format!(
        "{} didn't work: the phone and the screen don't understand each other",
        asked(ask)
    )
}
