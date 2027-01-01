//! The made-up people. Country code 999 is given to nobody, so their numbers can't be real.
use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::{Millis, PhoneNumber};
use sim_api::{Person, Who};

/// Somebody who can be called, and who can call.
#[derive(Debug)]
pub(crate) struct Character {
    pub name: &'static str,
    number: &'static str,
    when_called: &'static str,
    pub habit: Habit,
}

/// What somebody does when called. Times count from the start of the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Habit {
    /// Answers, and perhaps hangs up so long after that.
    Answers {
        after: Millis,
        hangs_up_after: Option<Millis>,
    },
    /// Refuses, and sends a text a little later.
    Refuses { after: Millis, text: &'static str },
    /// Talks to somebody else.
    Busy { after: Millis },
    /// Lets it ring.
    NeverAnswers,
}

pub(crate) static PEOPLE: [Character; 6] = [
    Character {
        name: "Anna",
        number: "+99900000001",
        when_called: "answers after 3 seconds",
        habit: Habit::Answers {
            after: Millis::secs(3),
            hangs_up_after: None,
        },
    },
    Character {
        name: "Mum",
        number: "+99900000002",
        when_called: "answers after 8 seconds, hangs up after 30",
        habit: Habit::Answers {
            after: Millis::secs(8),
            hangs_up_after: Some(Millis::secs(30)),
        },
    },
    Character {
        name: "Dad",
        number: "+99900000003",
        when_called: "refuses after 4 seconds, and sends a text instead",
        habit: Habit::Refuses {
            after: Millis::secs(4),
            text: "Nevaru runāt. Piezvanīšu vēlāk.",
        },
    },
    Character {
        name: "Jānis",
        number: "+99900000004",
        when_called: "is busy",
        habit: Habit::Busy {
            after: Millis::secs(2),
        },
    },
    Character {
        name: "Work",
        number: "+99900000005",
        when_called: "never answers, the network gives up after a minute",
        habit: Habit::NeverAnswers,
    },
    Character {
        name: "112 (made up)",
        number: "112",
        when_called: "answers after 2 seconds. Made up: this reaches nobody",
        habit: Habit::Answers {
            after: Millis::secs(2),
            hangs_up_after: None,
        },
    },
];

impl Character {
    fn is_called(&self, name: &str) -> bool {
        plain(self.name) == plain(name) || self.number == name
    }

    fn person(&self) -> Option<Person> {
        let number = PhoneNumber::new(self.number).ok()?;
        Some(Person {
            name: self.name.to_owned(),
            number,
            when_called: self.when_called.to_owned(),
        })
    }
}

/// Everybody, for the controls, and as contacts for the phone. JSON of this is also a list of `phone_api::Contact`.
pub fn people() -> Vec<Person> {
    PEOPLE.iter().filter_map(Character::person).collect()
}

/// Small letters, and those of Latvian without their marks.
fn plain(name: &str) -> String {
    let letter = |c| match c {
        'ā' => 'a',
        'č' => 'c',
        'ē' => 'e',
        'ģ' => 'g',
        'ī' => 'i',
        'ķ' => 'k',
        'ļ' => 'l',
        'ņ' => 'n',
        'š' => 's',
        'ū' => 'u',
        'ž' => 'z',
        other => other,
    };
    name.chars()
        .flat_map(char::to_lowercase)
        .map(letter)
        .collect()
}

/// The one with this number.
pub(crate) fn with_number(number: &PhoneNumber) -> Option<&'static Character> {
    PEOPLE
        .iter()
        .find(|person| person.number == number.as_str())
}

/// What to call whoever has this number.
pub(crate) fn name_of(number: Option<&PhoneNumber>) -> String {
    match number {
        None => alloc::format!("{}", Who::Hidden),
        Some(number) => with_number(number)
            .map_or_else(|| number.as_str(), |person| person.name)
            .to_owned(),
    }
}

/// The number of somebody. `None` inside if it is hidden. The error is for a name that nobody has.
pub(crate) fn number_of(who: &Who) -> Result<Option<PhoneNumber>, String> {
    match who {
        Who::Hidden => Ok(None),
        Who::Number(number) => Ok(Some(number.clone())),
        Who::Name(name) => PEOPLE
            .iter()
            .find(|person| person.is_called(name))
            .and_then(Character::person)
            .map(|person| Some(person.number))
            .ok_or_else(|| name.clone()),
    }
}
