//! The data folder.
//!
//! ```text
//! contacts.json        a list of {"name", "number"}. Only read, when the phone starts
//! texts/<number>.json  one text each
//! ```
//! A file is written under another name, made safe, and only then gets its own. So it is there with its old or with its new
//! content, whenever the phone is killed or the power is lost.
use crate::texts::HIGHEST;
use crate::{Kept, Text};
use phone_api::Contact;
use serde::de::DeserializeOwned;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::string::{String, ToString};
use std::vec::Vec;
use std::{format, vec};

pub(super) struct Data {
    texts: PathBuf,
}

impl Data {
    /// Also gives what can't be read. Such files stay as they are, and the phone starts without them.
    pub fn open(folder: &Path) -> io::Result<(Self, Kept, Vec<String>)> {
        let texts = folder.join("texts");
        fs::create_dir_all(&texts)?;
        File::open(folder)?.sync_all()?;
        let mut kept = Kept::default();
        let mut unreadable = vec![];
        match read::<Vec<Contact>>(&folder.join("contacts.json")) {
            Ok(contacts) => kept.contacts = contacts,
            Err(why) if why.kind() == io::ErrorKind::NotFound => {}
            Err(why) => unreadable.push(format!("contacts.json: {why}")),
        }
        for file in fs::read_dir(&texts)? {
            let path = file?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let Some((number, is_new)) = number(&name) else {
                unreadable.push(format!("texts/{name}: the phone gives no such names"));
                continue;
            };
            // Also of those that can't be read: a new text must not get the name of one.
            kept.last_text = kept.last_text.max(number);
            if is_new {
                // The phone was killed while it wrote this. Nobody was told that it is safe.
                if let Err(why) = fs::remove_file(&path) {
                    unreadable.push(format!("texts/{name}: {why}"));
                }
                continue;
            }
            match read::<Text>(&path) {
                Ok(text) if text.id.0 != number => {
                    unreadable.push(format!("texts/{name}: it has another number inside"));
                }
                Ok(text) => match text.check() {
                    Ok(()) => kept.texts.push(text),
                    Err(why) => unreadable.push(format!("texts/{name}: {why}")),
                },
                Err(why) => unreadable.push(format!("texts/{name}: {why}")),
            }
        }
        Ok((Self { texts }, kept, unreadable))
    }

    /// When this comes back without an error, the text is safe. With one, a text that wasn't there before isn't there now, as
    /// far as the disk still does anything.
    pub fn store(&self, text: &Text) -> io::Result<()> {
        // Somebody may have deleted the folder.
        fs::create_dir_all(&self.texts)?;
        let new = self.texts.join(format!("{}.new", text.id.0));
        let path = self.texts.join(format!("{}.json", text.id.0));
        let was_there = path.exists();
        let stored = self.write(text, &new, &path);
        if stored.is_err() {
            let _ = fs::remove_file(&new);
            if !was_there {
                let _ = fs::remove_file(&path);
            }
        }
        stored
    }

    fn write(&self, text: &Text, new: &Path, path: &Path) -> io::Result<()> {
        let mut file = File::create(new)?;
        file.write_all(&serde_json::to_vec(text)?)?;
        file.sync_all()?;
        fs::rename(new, path)?;
        File::open(&self.texts)?.sync_all()
    }
}

/// The number in `<number>.json` or `<number>.new`, and whether it is the second. Only names as the phone writes them: `07.json`
/// would be a second text with the number 7.
fn number(name: &str) -> Option<(u64, bool)> {
    let (number, kind) = name.split_once('.')?;
    let is_new = match kind {
        "json" => false,
        "new" => true,
        _ => return None,
    };
    let value: u64 = number.parse().ok()?;
    (value <= HIGHEST && value.to_string() == number).then_some((value, is_new))
}

fn read<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    // Reading a pipe could wait for ever.
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::other("it isn't a file"));
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
