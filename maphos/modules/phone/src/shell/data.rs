//! The data folder.
//!
//! ```text
//! contacts.json        a list of {"name", "number"}. Only read, when the phone starts
//! texts/<number>.json  one text each
//! ```
//! A file is written under another name, made safe, and only then gets its own. So it is there with its old or with its new
//! content, whenever the phone is killed or the power is lost.
use crate::{Kept, Text};
use phone_api::Contact;
use serde::de::DeserializeOwned;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::string::String;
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
            let number = path
                .file_stem()
                .and_then(|name| name.to_str()?.parse().ok());
            let kind = path.extension().and_then(|kind| kind.to_str());
            let (Some(number), Some(kind)) = (number, kind) else {
                continue;
            };
            kept.last_text = kept.last_text.max(number);
            if kind == "new" {
                // The phone was killed while it wrote this. Nobody was told that it is safe.
                fs::remove_file(&path)?;
                continue;
            }
            match read::<Text>(&path) {
                Ok(text) if text.id.0 == number => kept.texts.push(text),
                Ok(_) => unreadable.push(format!("texts/{number}.json has another number inside")),
                Err(why) => unreadable.push(format!("texts/{number}.json: {why}")),
            }
        }
        Ok((Self { texts }, kept, unreadable))
    }

    /// When this comes back, the text is safe.
    pub fn store(&self, text: &Text) -> io::Result<()> {
        // Somebody may have deleted the folder.
        fs::create_dir_all(&self.texts)?;
        let new = self.texts.join(format!("{}.new", text.id.0));
        let mut file = File::create(&new)?;
        file.write_all(&serde_json::to_vec(text)?)?;
        file.sync_all()?;
        fs::rename(&new, self.texts.join(format!("{}.json", text.id.0)))?;
        File::open(&self.texts)?.sync_all()
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
