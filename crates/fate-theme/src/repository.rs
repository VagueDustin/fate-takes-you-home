// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The themes there are: the shipped ones, and the user's own folder.

mod error;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub use error::RepositoryError;

use crate::contrast::hard_to_read;
use crate::defaults::{FATE_THEME_ID, fate_document};
use crate::document::ThemeDocument;
use crate::theme::{RadialWash, Theme};
use crate::validator::{Diagnostic, Validation, is_valid_id, validate_document, validate_resolved};
use crate::{built_in, files, loader, resolver};

const SCHEMA_FILE: &str = "theme.schema.json";

/// Where a theme came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThemeOrigin {
    /// Shipped inside the app, and read-only.
    BuiltIn,
    /// A file in the user's themes folder.
    User,
}

/// One theme, with what is needed to list and edit it.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeEntry {
    /// Its id.
    pub id: String,
    /// What its file says.
    pub document: ThemeDocument,
    /// Where it came from.
    pub origin: ThemeOrigin,
    /// What is wrong with the file. A theme with errors is still listed, so they can be shown.
    pub validation: Validation,
    /// Its file, when it is the user's.
    pub source_path: Option<PathBuf>,
}

impl ThemeEntry {
    /// The name to show, or the id when it has none.
    #[must_use]
    pub fn display_name(&self) -> &str {
        self.document.name.as_deref().unwrap_or(&self.id)
    }

    /// Whether it can be changed in place.
    #[must_use]
    pub fn is_editable(&self) -> bool {
        self.origin == ThemeOrigin::User
    }
}

/// A theme from somewhere else, checked and waiting to be taken in.
#[derive(Debug, Clone, PartialEq)]
pub struct Incoming {
    /// What the file says.
    pub document: ThemeDocument,
    /// The name of the user's own theme that has the same id.
    pub replaces: Option<String>,
    /// The id it is based on, when there is no such theme here.
    pub missing_parent: Option<String>,
    /// Whether some of its text would be hard to read.
    pub hard_to_read: bool,
}

impl Incoming {
    /// The name to show, or the id when it has none.
    #[must_use]
    pub fn display_name(&self) -> &str {
        self.document
            .name
            .as_deref()
            .or(self.document.id.as_deref())
            .unwrap_or("This theme")
    }
}

/// A file in the themes folder that could not be read as a theme at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableTheme {
    /// The file.
    pub path: PathBuf,
    /// Why not.
    pub problem: Diagnostic,
}

/// Finds, resolves and stores themes.
///
/// A user theme hides the shipped one with the same id, so somebody can replace FATE and still get
/// it back by deleting their file. Watching the folder is left to the caller, who then calls
/// [`reload`](Self::reload).
#[derive(Debug)]
pub struct ThemeRepository {
    user_folder: PathBuf,
    /// Keyed by the id in lower case, because ids match whatever their case.
    entries: BTreeMap<String, ThemeEntry>,
    unreadable: Vec<UnreadableTheme>,
}

impl ThemeRepository {
    /// Loads the shipped themes and whatever is in the user's folder, which need not exist.
    #[must_use]
    pub fn new(user_folder: impl Into<PathBuf>) -> Self {
        let mut repository = Self {
            user_folder: user_folder.into(),
            entries: BTreeMap::new(),
            unreadable: Vec::new(),
        };
        repository.reload();
        repository
    }

    /// The user's themes folder.
    #[must_use]
    pub fn user_folder(&self) -> &Path {
        &self.user_folder
    }

    /// Reads everything again.
    pub fn reload(&mut self) {
        self.entries = shipped_themes();
        self.unreadable.clear();

        for path in theme_files(&self.user_folder) {
            match loader::load(&path) {
                Ok(loaded) => self.insert(ThemeEntry {
                    id: loaded.document.id.clone().unwrap_or_default(),
                    document: loaded.document,
                    origin: ThemeOrigin::User,
                    validation: loaded.validation,
                    source_path: Some(path),
                }),
                Err(problem) => {
                    log::warn!("Skipped '{}': {}", file_name(&path), problem.message);
                    self.unreadable.push(UnreadableTheme { path, problem });
                }
            }
        }
    }

    /// Leaves a note and the JSON Schema in the user's folder, creating it if need be.
    ///
    /// The shipped themes are deliberately not copied in: a copy would hide the original, and
    /// every one of them would look like something the user had made.
    pub fn prepare_user_folder(&self) -> io::Result<()> {
        fs::create_dir_all(&self.user_folder)?;

        let readme = self.user_folder.join("README.txt");
        if !readme.exists() {
            files::write_atomically(&readme, built_in::README)?;
        }

        // Nobody edits the schema by hand, and a new version may know new options.
        let schema = self.user_folder.join(SCHEMA_FILE);
        if fs::read(&schema).ok().as_deref() != Some(built_in::SCHEMA.as_bytes()) {
            files::write_atomically(&schema, built_in::SCHEMA)?;
        }
        Ok(())
    }

    /// Every theme, shipped ones first, each group alphabetical.
    #[must_use]
    pub fn list(&self) -> Vec<&ThemeEntry> {
        let mut entries: Vec<&ThemeEntry> = self.entries.values().collect();
        entries.sort_by_cached_key(|entry| (entry.origin, entry.display_name().to_lowercase()));
        entries
    }

    /// Files in the user's folder that are not themes, with the reason.
    #[must_use]
    pub fn unreadable(&self) -> &[UnreadableTheme] {
        &self.unreadable
    }

    /// Finds a theme by id, whatever its case.
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&ThemeEntry> {
        self.entries.get(&key(id))
    }

    /// The complete theme with this id, or FATE when there is none, so that deleting the theme in
    /// use leaves the app looking right.
    #[must_use]
    pub fn resolve(&self, id: &str) -> Theme {
        let Some(entry) = self.find(id).or_else(|| self.find(FATE_THEME_ID)) else {
            return self.resolve_draft(&fate_document());
        };
        let mut theme = self.resolve_draft(&entry.document);
        theme.built_in = entry.origin == ThemeOrigin::BuiltIn;
        theme.source_path.clone_from(&entry.source_path);
        theme
    }

    /// Completes a document that is not saved anywhere, for a live preview.
    #[must_use]
    pub fn resolve_draft(&self, draft: &ThemeDocument) -> Theme {
        resolver::resolve(draft, |id| self.find(id).map(|entry| &entry.document))
    }

    /// The light behind the page that a document would have if it declared none of its own.
    #[must_use]
    pub fn inherited_wash(&self, draft: &ThemeDocument) -> Vec<RadialWash> {
        let mut without = draft.clone();
        if let Some(colours) = &mut without.colours {
            colours.depth_wash = None;
        }
        self.resolve_draft(&without).colours.depth_wash
    }

    /// Everything wrong with a document, both as written and once resolved.
    #[must_use]
    pub fn validate_draft(&self, draft: &ThemeDocument) -> Validation {
        let mut found = validate_document(draft);
        let resolved = validate_resolved(&self.resolve_draft(draft));
        found.diagnostics.extend(resolved.diagnostics);
        found
    }

    /// Writes a theme into the user's folder and returns its file.
    ///
    /// Saving again goes back to the file the theme was read from, whatever that is called. A
    /// shipped theme is never replaced this way, nor is a file holding something else. When the
    /// file has notes in it, or keys this version does not know, a copy of it is left beside it
    /// first.
    pub fn save(&mut self, mut document: ThemeDocument) -> Result<PathBuf, RepositoryError> {
        // It goes into the file, so without it here the theme would differ from its own file, and
        // look as though somebody had changed it.
        document
            .schema
            .get_or_insert_with(|| loader::SCHEMA_URL.to_owned());
        let id = document.id.clone().unwrap_or_default();
        let path = self.destination(&id)?;
        keep_notes(&path).map_err(RepositoryError::Write)?;
        write(&document, &path)?;

        self.insert(ThemeEntry {
            validation: validate_document(&document),
            document,
            id,
            origin: ThemeOrigin::User,
            source_path: Some(path.clone()),
        });
        Ok(path)
    }

    /// Makes an editable theme based on another, and returns its id.
    ///
    /// It inherits rather than copying, so it stays short and follows changes to the original.
    pub fn duplicate(&mut self, id: &str, author: &str) -> Result<String, RepositoryError> {
        let original = self
            .find(id)
            .ok_or_else(|| RepositoryError::NotFound(id.to_owned()))?;
        let name = original.display_name();
        let document = ThemeDocument {
            name: Some(format!("{name} (copy)")),
            description: Some(format!("Based on {name}.")),
            based_on: Some(original.id.clone()),
            ..ThemeDocument::default()
        };
        self.add_new(document, &format!("{id}-copy"), author)
    }

    /// Makes a new theme based on FATE, and returns its id.
    pub fn create(&mut self, author: &str) -> Result<String, RepositoryError> {
        let document = ThemeDocument {
            name: Some("My Theme".to_owned()),
            description: Some("A theme of my own.".to_owned()),
            based_on: Some(FATE_THEME_ID.to_owned()),
            ..ThemeDocument::default()
        };
        self.add_new(document, "my-theme", author)
    }

    /// Saves a document as a theme of its own, with an id made from its name, and returns the id.
    pub fn save_as_new(
        &mut self,
        document: ThemeDocument,
        author: &str,
    ) -> Result<String, RepositoryError> {
        let name = document.name.clone().unwrap_or_default();
        self.add_new(document, &name, author)
    }

    /// Calls a user theme something else. Its id and its file stay, because others may be based on
    /// it.
    pub fn rename(&mut self, id: &str, name: &str) -> Result<(), RepositoryError> {
        let entry = self
            .find(id)
            .ok_or_else(|| RepositoryError::NotFound(id.to_owned()))?;
        let document = ThemeDocument {
            name: Some(name.trim().to_owned()),
            ..entry.document.clone()
        };
        self.save(document).map(|_| ())
    }

    /// Copies a theme file in and returns the id it was given.
    ///
    /// The id is made unique first, so an import never replaces a theme that is already here.
    pub fn import(&mut self, source: &Path) -> Result<String, RepositoryError> {
        let incoming = self.read_import(source)?;
        self.take_in(incoming, false)
    }

    /// Reads and checks a theme file from somewhere else, taking nothing in yet.
    pub fn read_import(&self, source: &Path) -> Result<Incoming, RepositoryError> {
        let loaded = loader::load(source).map_err(|problem| {
            RepositoryError::NotATheme(Validation {
                diagnostics: vec![problem],
            })
        })?;
        if !loaded.validation.is_valid() {
            return Err(RepositoryError::NotATheme(loaded.validation));
        }

        let mut document = loaded.document;
        // Only for a file from elsewhere. One somebody has just begun in the themes folder is a
        // theme because it is there.
        if !document.looks_like_a_theme() {
            return Err(RepositoryError::NothingInIt);
        }
        // The file beside it, where there was one, does not come too.
        document.schema = None;
        let id = document.id.as_deref().unwrap_or_default();
        Ok(Incoming {
            // A shipped theme is never replaced: the newcomer is given another id.
            replaces: self
                .find(id)
                .filter(|entry| entry.is_editable())
                .map(|entry| entry.display_name().to_owned()),
            missing_parent: document
                .based_on
                .clone()
                .filter(|parent| !parent.is_empty() && self.find(parent).is_none()),
            hard_to_read: !hard_to_read(&self.resolve_draft(&document).colours).is_empty(),
            document,
        })
    }

    /// Takes in a theme that was read, and returns the id it has here. With `replace` it goes over
    /// the user's own theme of the same id; otherwise it is given an id nothing is using.
    pub fn take_in(
        &mut self,
        incoming: Incoming,
        replace: bool,
    ) -> Result<String, RepositoryError> {
        let mut document = incoming.document;
        let wanted = document.id.as_deref().unwrap_or("imported-theme");
        let id = if replace && incoming.replaces.is_some() && self.find(wanted).is_some() {
            wanted.to_owned()
        } else {
            self.unique_id(wanted)
        };
        if id != wanted
            && let Some(name) = document.name.as_mut()
            && incoming.replaces.as_ref() == Some(name)
        {
            // Two of the same name could not be told apart in a list.
            name.push_str(" (new)");
        }
        document.id = Some(id.clone());
        self.save(document)?;
        Ok(id)
    }

    /// Writes a theme to a file the user chose.
    ///
    /// Whatever it inherits from the user's own themes is written into it, because whoever gets the
    /// file has only the shipped ones.
    pub fn export(&self, id: &str, destination: &Path) -> Result<(), RepositoryError> {
        let entry = self
            .find(id)
            .ok_or_else(|| RepositoryError::NotFound(id.to_owned()))?;
        let document = resolver::flatten(
            &entry.document,
            |id| self.find(id).map(|entry| &entry.document),
            |id| self.find(id).is_some_and(|entry| !entry.is_editable()),
        );
        write(&document, destination)
    }

    /// Deletes a user theme. If it was hiding a shipped one, that comes back.
    pub fn delete(&mut self, id: &str) -> Result<(), RepositoryError> {
        self.delete_with(id, |path| fs::remove_file(path))
    }

    /// The same, with the last step handed in, so that a file that will not go can be tried.
    fn delete_with(
        &mut self,
        id: &str,
        remove: impl FnOnce(&Path) -> io::Result<()>,
    ) -> Result<(), RepositoryError> {
        let entry = self
            .find(id)
            .ok_or_else(|| RepositoryError::NotFound(id.to_owned()))?;
        let Some(path) = &entry.source_path else {
            return Err(RepositoryError::BuiltIn(entry.id.clone()));
        };
        match remove(path) {
            // Already gone is what was asked for.
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(RepositoryError::Delete(error));
            }
            _ => {}
        }
        self.reload();
        Ok(())
    }

    /// The nearest valid id to `desired` that nothing is using, numbered if it has to be.
    #[must_use]
    pub fn unique_id(&self, desired: &str) -> String {
        let basis = sanitise_id(desired);
        let mut candidate = basis.clone();
        let mut number = 2;
        // The file is checked as well as the id: it may hold a theme that does not parse just now,
        // or one whose id is not its name.
        while self.find(&candidate).is_some() || self.path_for(&candidate).exists() {
            candidate = format!("{basis}-{number}");
            number += 1;
        }
        candidate
    }

    fn add_new(
        &mut self,
        document: ThemeDocument,
        desired_id: &str,
        author: &str,
    ) -> Result<String, RepositoryError> {
        let id = self.unique_id(desired_id);
        self.save(ThemeDocument {
            id: Some(id.clone()),
            author: Some(author.to_owned()),
            version: Some("1.0.0".to_owned()),
            ..document
        })?;
        Ok(id)
    }

    /// Where to save a theme, if it may be saved.
    fn destination(&self, id: &str) -> Result<PathBuf, RepositoryError> {
        if id.trim().is_empty() {
            return Err(RepositoryError::MissingId);
        }
        if let Some(entry) = self.find(id) {
            return entry
                .source_path
                .clone()
                .ok_or_else(|| RepositoryError::BuiltIn(id.to_owned()));
        }
        // From here the id becomes a file name, so it must not be able to name anything else.
        if !is_valid_id(id) {
            return Err(RepositoryError::InvalidId(id.to_owned()));
        }
        let path = self.path_for(id);
        if path.exists() {
            return Err(RepositoryError::FileTaken(file_name(&path)));
        }
        Ok(path)
    }

    fn path_for(&self, id: &str) -> PathBuf {
        self.user_folder.join(format!("{id}.json"))
    }

    fn insert(&mut self, entry: ThemeEntry) {
        if !entry.validation.is_valid() {
            let problems = entry.validation.error_text("; ");
            log::warn!("Theme '{}' has errors: {problems}", entry.id);
        }
        self.entries.insert(key(&entry.id), entry);
    }
}

/// Turns any text into a valid id.
#[must_use]
pub fn sanitise_id(text: &str) -> String {
    const LONGEST: usize = 64;

    let mut id = String::with_capacity(text.len().min(LONGEST));
    for c in text.chars() {
        if id.len() == LONGEST {
            break;
        }
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    if id.ends_with('-') {
        id.pop();
    }
    if id.is_empty() {
        id.push_str("theme");
    }
    id
}

fn key(id: &str) -> String {
    id.to_ascii_lowercase()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn write(document: &ThemeDocument, path: &Path) -> Result<(), RepositoryError> {
    let text = loader::serialise(document)?;
    files::write_atomically(path, &text).map_err(RepositoryError::Write)
}

/// Copies a file that is about to be written over to one beside it, if the person who wrote it
/// would miss something. The copy ends in `.bak`, so it is not taken for a theme.
fn keep_notes(path: &Path) -> io::Result<()> {
    match files::read_text(path) {
        Ok(text) if !loader::would_lose(&text) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        // What cannot be read cannot be shown to be worthless.
        _ => {}
    }
    let copy = |number: u32| {
        let mut name = path.as_os_str().to_owned();
        name.push(match number {
            1 => ".bak".to_owned(),
            n => format!(".{n}.bak"),
        });
        PathBuf::from(name)
    };
    // Each time notes are written and lost again there is another. The first may be the best.
    let free = (1..)
        .map(copy)
        .find(|copy| !copy.exists())
        .unwrap_or_else(|| copy(1));
    fs::copy(path, &free)?;
    log::info!(
        "'{}' was kept as '{}' before it was written over",
        file_name(path),
        file_name(&free)
    );
    Ok(())
}

fn shipped_themes() -> BTreeMap<String, ThemeEntry> {
    let mut entries = BTreeMap::new();
    for (id, json) in built_in::THEMES {
        match loader::parse(json, None) {
            Ok(loaded) => {
                let entry = ThemeEntry {
                    id: (*id).to_owned(),
                    document: loaded.document,
                    origin: ThemeOrigin::BuiltIn,
                    validation: loaded.validation,
                    source_path: None,
                };
                entries.insert(key(id), entry);
            }
            // The tests make sure this cannot ship. If it did, one missing theme beats no app.
            Err(problem) => log::error!("The shipped theme '{id}' is broken: {problem}"),
        }
    }
    entries
}

/// The theme files in a folder, in name order so that two files with one id always settle the
/// same way.
fn theme_files(folder: &Path) -> Vec<PathBuf> {
    let listing = match fs::read_dir(folder) {
        Ok(listing) => listing,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                log::warn!("Could not list themes in '{}': {error}", folder.display());
            }
            return Vec::new();
        }
    };

    let mut files: Vec<PathBuf> = listing
        .filter_map(|item| Some(item.ok()?.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
                && !file_name(path).eq_ignore_ascii_case(SCHEMA_FILE)
                && path.is_file()
        })
        .collect();
    files.sort();
    files
}
