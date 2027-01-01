// SPDX-License-Identifier: MIT
//! Turning settings sync on, following a profile, a round of sync and what
//! the application then applies (mitcad#1959).
//!
//! A **round** ([`run`]) reads what the profile holds now, merges it with
//! this computer's settings, saves this computer's changes as the profile's
//! next version, and leaves the profile's changes in the state file. The
//! application then **takes** them ([`take`], no network): it gets each
//! setting to write, except one the user changed since the round read it.
//! When another computer saves between the round's read and its save, the
//! service refuses the save and the round starts over with the newer
//! version ([`MOST_TRIES`]).
//!
//! The state file is changed by one command at a time; a round that finds
//! it changed meanwhile (sync turned off, another profile followed) keeps
//! nothing of its own and says so (`again`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use mitcad_model::file::utc_text;
use serde_json::{Map, Value, json};

use super::catalogue::{self, Class};
use super::files::{self, FileMap};
use super::merge::{self, Merge, Unknown, Values, is_locked, same};
use super::profile::{self, Device, Effective, Profile, Writing};
use super::state::{Followed, Incoming, IncomingFile, State};
use super::values::{self, Applicable, Likeness};
use crate::error::{CloudError, ErrorClass, Result};
use crate::events::{self, Watching};
use crate::http::{Service, segment};
use crate::session;
use crate::types::MissingBlob;
use crate::workcopy::sha256_hex;

/// A lost race starts the round over at most this often.
const MOST_TRIES: usize = 6;

/// The state file's place, and one command at a time on it.
pub struct Place {
    path: PathBuf,
}

static STATE: Mutex<()> = Mutex::new(());

fn hold() -> MutexGuard<'static, ()> {
    STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Place {
    pub fn new(path: &str) -> Self {
        Self { path: path.into() }
    }

    fn load(&self) -> State {
        let _held = hold();
        State::load(&self.path)
    }

    /// Changes the state in the file.
    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> Result<T> {
        let _held = hold();
        let mut state = State::load(&self.path);
        let out = change(&mut state);
        state.save(&self.path)?;
        Ok(out)
    }

    /// Saves `next` unless the file is no longer as `was`; whether it did.
    fn replace(&self, was: &State, next: &mut State) -> Result<bool> {
        let _held = hold();
        if State::load(&self.path) != *was {
            return Ok(false);
        }
        next.save(&self.path)?;
        Ok(true)
    }
}

/// This computer as the application gives it with a command.
#[derive(Debug, Clone, Default)]
pub struct Local {
    /// The stored settings by key: a text or a list of texts each.
    pub stored: Map<String, Value>,
    /// The user's library folder ("" none).
    pub folder: PathBuf,
    /// `linux`, `windows` or `macos`.
    pub platform: String,
    pub device_name: String,
    pub app_version: String,
    /// Names for keys the catalogue names only in general.
    pub labels: Map<String, Value>,
}

impl Local {
    fn platform_name(&self) -> &str {
        match self.platform.as_str() {
            "windows" => "Windows",
            "macos" => "macOS",
            "linux" => "Linux",
            other => other,
        }
    }

    /// How the service is told about this computer: its name, system and
    /// MitCad version, nothing else.
    fn device(&self, name: &str, profile: &str) -> Value {
        let mut body = json!({
            "name": if name.trim().is_empty() { "Computer" } else { name.trim() },
            "platform": self.platform_name(),
            "app_version": self.app_version.chars().take(60).collect::<String>(),
        });
        if !profile.is_empty() {
            body["profile_id"] = json!(profile);
        }
        body
    }

    fn label(&self, key: &str) -> String {
        self.labels
            .get(key)
            .and_then(Value::as_str)
            .or_else(|| catalogue::synced_rule(key).map(|rule| rule.label))
            .unwrap_or("")
            .to_owned()
    }
}

fn off() -> CloudError {
    CloudError::invalid("settings sync is off on this computer")
}

fn now() -> String {
    utc_text(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    )
}

/// The signed-in account; the app's own identity has no profiles.
fn account(service: &Service) -> Result<String> {
    if session::is_key_session(service) {
        return Err(CloudError::new(
            ErrorClass::SignedOut,
            "sign in with a MitCad Cloud account to sync settings",
        ));
    }
    session::account_id(service).ok_or_else(|| {
        CloudError::new(
            ErrorClass::SignedOut,
            "you are not signed in to MitCad Cloud",
        )
    })
}

// ---------------------------------------------------------------------------
// The merge of one reading of the profile

/// A reading of the profile merged with this computer.
struct Settled {
    values: Merge,
    files: Merge,
    applicable: Applicable,
    mine: Values,
    my_files: FileMap,
}

/// The categories of a newly followed profile; one made without any gets
/// the usual ones.
fn categories_of(profile: &Profile) -> Vec<String> {
    if profile.categories.is_empty() && profile.head_version == 0 {
        catalogue::default_categories()
    } else {
        profile.categories.clone()
    }
}

/// Merges the settings and files of this computer with what the profile
/// holds, from `state`'s base, which first follows the defaults that changed
/// since it was made.
fn settle(state: &mut State, local: &Local, effective: &Effective) -> Settled {
    let categories = categories_of(&effective.profile);
    let locks = &effective.locked_keys;
    let mut applicable =
        values::for_platform(&effective.values, &categories, &local.platform, locks);
    let mut mine = values::from_app(&local.stored, &categories);
    follow_changed_defaults(state, &mine, &applicable.values);
    // A value this platform cannot use is left alone on both sides, until
    // the user gives the setting another one here.
    let mut base = state.base.clone();
    let mut left: Values = Values::new();
    for key in &applicable.not_here {
        let here = mine.get(key).cloned().unwrap_or(Value::Null);
        match base.get(key) {
            Some(was) if !same(was, &here) => {
                applicable.values.insert(key.clone(), was.clone());
            }
            _ => {
                mine.remove(key);
                base.remove(key);
                left.insert(key.clone(), here);
            }
        }
    }
    // Only what is synced now is merged: a category turned off leaves the
    // settings as they are here.
    base.retain(|key, _| {
        catalogue::synced_rule(key)
            .is_some_and(|rule| categories.iter().any(|c| c == rule.category))
    });
    let is_new = |category: &str| !state.categories.iter().any(|c| c == category);
    let has_any = |category: &str| {
        applicable
            .values
            .keys()
            .any(|key| catalogue::synced_rule(key).is_some_and(|rule| rule.category == category))
    };
    let alike = Likeness::new(&local.platform, &[&base, &mine, &applicable.values]);
    let mut merged = merge::merge(
        &base,
        &mine,
        &applicable.values,
        |key, a, b| alike.same(key, a, b),
        |key| is_locked(key, locks),
        |key| match catalogue::synced_rule(key) {
            Some(rule) if is_new(rule.category) => {
                if has_any(rule.category) {
                    Unknown::Theirs
                } else {
                    Unknown::TheirsIfSet
                }
            }
            Some(rule) if !rule.is_prefix() => Unknown::TheirsIfSet,
            _ => Unknown::Default,
        },
    );
    merged.merged.extend(left);
    // Every single key of the catalogue has been synced now, also one at
    // its default.
    for rule in catalogue::RULES {
        if rule.class == Class::Synced
            && !rule.is_prefix()
            && categories.iter().any(|c| c == rule.category)
        {
            merged
                .merged
                .entry(rule.key.to_owned())
                .or_insert(Value::Null);
        }
    }

    let my_files = files::read(&local.folder, &categories);
    let usable = |map: &FileMap| -> Values {
        let mut kept = map.clone();
        kept.retain(|path, _| files::usable(path, &categories));
        files::as_values(&kept)
    };
    let files = merge::merge(
        &usable(&state.base_files),
        &files::as_values(&my_files),
        &usable(&effective.file_map()),
        |_, a, b| same(a, b),
        |path| is_locked(path, locks),
        |path| match catalogue::file_category(path) {
            Some(category) if is_new(category) => Unknown::TheirsIfSet,
            _ => Unknown::Default,
        },
    );
    Settled {
        values: merged,
        files,
        applicable,
        mine,
        my_files,
    }
}

/// A default that changed since `state`'s base was made (mitcad#8066): there
/// "none stored" and the earlier default were one setting, and now they are
/// two. Read with the new default alone, a computer without a stored value
/// would seem to have put the profile's off back to the default, and would
/// send that over the off somebody chose. So where nothing changed here since
/// the last round, the base becomes what is stored here, and the profile's
/// value is taken; a value stored here that the profile has none of was never
/// sent, being the default then, and goes out now.
fn follow_changed_defaults(state: &mut State, mine: &Values, theirs: &Values) {
    for (key, earlier) in catalogue::CHANGED_DEFAULTS
        .iter()
        .skip(state.defaults_known)
    {
        let Some(earlier) =
            catalogue::synced_rule(key).and_then(|rule| values::encode(rule, &json!(earlier)))
        else {
            continue;
        };
        let Some(was) = state.base.get_mut(*key) else {
            continue;
        };
        let then = |value: &Value| {
            if value.is_null() {
                earlier.clone()
            } else {
                value.clone()
            }
        };
        let here = mine.get(*key).unwrap_or(&Value::Null);
        *was = if !same(&then(was), &then(here)) {
            then(was)
        } else if theirs.get(*key).is_none_or(Value::is_null) {
            Value::Null
        } else {
            here.clone()
        };
    }
    state.defaults_known = catalogue::CHANGED_DEFAULTS.len();
}

/// What a round did.
#[derive(Default)]
struct Done {
    pushed: usize,
    incoming: usize,
    both: usize,
    refused: Vec<String>,
    /// The computer whose changes came ("" its name is not known); `None`:
    /// none came from another computer.
    merged_from: Option<String>,
    /// The newest version of the profile now.
    version: i64,
}

/// One round on `state` (already following a profile): `effective` is the
/// first reading.
fn round(
    service: &Service,
    place: &Place,
    local: &Local,
    state: &mut State,
    mut effective: Effective,
) -> Result<Done> {
    let mut done = Done::default();
    let mut last_error = None;
    for _ in 0..MOST_TRIES {
        let settled = settle(state, local, &effective);
        let categories = categories_of(&effective.profile);
        // A category turned off leaves the profile's document too.
        let recut = categories != state.categories && effective.own_version > 0;
        done.version = effective.own_version;
        if !settled.values.push.is_empty() || !settled.files.push.is_empty() || recut {
            match save(service, local, state, &effective, &settled, &categories) {
                Ok(version) => {
                    done.version = version;
                    done.pushed = settled.values.push.len() + settled.files.push.len();
                }
                // Another computer saved first, or a lock was set since the
                // profile was read: read it again, merge again.
                Err(error)
                    if error.class == ErrorClass::NotNewest
                        || error.code() == Some("locked_setting") =>
                {
                    effective = profile::effective(service, &state.profile_id)?;
                    last_error = Some(error);
                    continue;
                }
                Err(error) => return Err(error),
            }
        }
        download(service, place, &settled, &effective)?;
        done.incoming = settled.values.take.len() + settled.files.take.len();
        done.both = settled.values.both.len() + settled.files.both.len();
        done.refused.clone_from(&settled.values.refused);
        if done.pushed > 0 && done.incoming > 0 {
            // Both sides had changes.
            done.merged_from = other_computer(service, state, effective.own_version);
        }
        keep(state, &effective, settled, categories, &done);
        return Ok(done);
    }
    Err(last_error.unwrap_or_else(|| CloudError::invalid("the settings could not be saved")))
}

/// The other computer that saved in the profile since this one last saw it,
/// up to the version `newest`; `None` when none did: the changes came from
/// the organization's profile, or were made on the web.
fn other_computer(service: &Service, state: &State, newest: i64) -> Option<String> {
    if newest <= state.seen_version {
        return None;
    }
    let path = format!(
        "sync/profiles/{}/versions",
        segment(&state.profile_id).ok()?
    );
    let Ok(answer) = session::with_api(service, |api| api.get_json(&path)) else {
        return Some(String::new()); // somebody did
    };
    answer["items"]
        .as_array()?
        .iter()
        .filter(|version| {
            version["number"]
                .as_i64()
                .is_some_and(|number| number > state.seen_version && number <= newest)
        })
        .filter_map(|version| version["device_name"].as_str())
        .find(|name| !name.is_empty() && *name != state.device_name)
        .map(str::to_owned)
}

/// Uploads what the profile's space lacks and saves the next version; the
/// profile's newest version then.
fn save(
    service: &Service,
    local: &Local,
    state: &State,
    effective: &Effective,
    settled: &Settled,
    categories: &[String],
) -> Result<i64> {
    let wanted: Vec<(String, u64, PathBuf)> = settled
        .files
        .push
        .iter()
        .filter_map(|(path, file)| {
            let file = files::file_of(file)?;
            Some((file.sha256, file.size, files::place(&local.folder, path)))
        })
        .collect();
    if !wanted.is_empty() {
        let space = effective.profile.space_id.clone();
        let list: Vec<(String, u64)> = wanted
            .iter()
            .map(|(sha256, size, _)| (sha256.clone(), *size))
            .collect();
        let missing = session::with_api(service, |api| api.missing_blobs(&space, &list))?;
        for blob in &missing.missing {
            upload(service, &space, blob, &wanted)?;
        }
    }
    let document = profile::own_document(service, &state.profile_id, effective.own_version)?;
    let writing = Writing {
        platform: &local.platform,
        categories,
        locks: &effective.locked_keys,
        based: effective.organization().is_some(),
        for_platform: settled
            .applicable
            .overridden
            .union(&settled.applicable.not_here)
            .cloned()
            .collect::<BTreeSet<_>>(),
        own_shortcuts: state.own_shortcuts,
        labels: Some(&local.labels),
    };
    let push = &settled.values.push;
    let before = document.clone();
    let document = profile::edited(document, push, &settled.files.push, &writing);
    // Without a change of this computer's only what the profile no longer
    // syncs goes: nothing to save when there was none of it.
    let count = |document: &Value| document["files"].as_array().map_or(0, Vec::len);
    if push.is_empty()
        && settled.files.push.is_empty()
        && document["values"] == before["values"]
        && count(&document) == count(&before)
    {
        return Ok(effective.own_version);
    }
    let summary = profile::summary(push, &settled.files.push, Some(&local.labels));
    profile::save_version(
        service,
        &state.profile_id,
        effective.own_version,
        &document,
        &summary,
    )
}

fn upload(
    service: &Service,
    space: &str,
    blob: &MissingBlob,
    wanted: &[(String, u64, PathBuf)],
) -> Result<()> {
    let Some((_, _, path)) = wanted.iter().find(|(sha256, _, _)| *sha256 == blob.sha256) else {
        return Ok(());
    };
    let data = std::fs::read(path)
        .map_err(|e| CloudError::io("cannot read a file of your library", &e))?;
    if sha256_hex(&data) != blob.sha256 {
        // Saved again meanwhile: the next round takes it as it is then.
        return Err(CloudError::new(
            ErrorClass::NotNewest,
            "a file of your library changed while it was uploaded",
        ));
    }
    session::with_api(service, |api| api.upload_blob(space, blob, data.clone()))
}

/// Fetches the files the profile brings into the staging folder.
fn download(
    service: &Service,
    place: &Place,
    settled: &Settled,
    effective: &Effective,
) -> Result<()> {
    for (path, file) in &settled.files.take {
        let Some(file) = files::file_of(file) else {
            continue; // the file goes
        };
        let to = files::staged(&place.path, &file.sha256);
        if to.exists() {
            continue;
        }
        let Some(from) = effective.files.iter().find(|f| f.path == *path) else {
            continue;
        };
        let api_path = format!(
            "sync/profiles/{}/files/{}",
            segment(&from.profile_id)?,
            segment(&file.sha256)?
        );
        let data = session::with_api(service, |api| api.get_bytes(&api_path, files::MAX_FILE))?;
        if sha256_hex(&data) != file.sha256 {
            return Err(CloudError::new(
                ErrorClass::Other,
                "a file of the settings profile arrived damaged",
            ));
        }
        let failed =
            |e: std::io::Error| CloudError::io("cannot keep a file of the settings profile", &e);
        if let Some(folder) = to.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        mitcad_model::file::write_atomically(&to, &data).map_err(failed)?;
    }
    Ok(())
}

/// The state after a round: the new base for what both sides agree on, the
/// rest waiting to be taken.
fn keep(
    state: &mut State,
    effective: &Effective,
    settled: Settled,
    categories: Vec<String>,
    done: &Done,
) {
    let mut base = settled.values.merged;
    state.incoming.clear();
    for (key, value) in settled.values.take {
        // Until it is taken the base is as it was.
        match state.base.get(&key) {
            Some(was) => base.insert(key.clone(), was.clone()),
            None => base.remove(&key),
        };
        let was = settled.mine.get(&key).cloned().unwrap_or(Value::Null);
        state.incoming.insert(key, Incoming { value, was });
    }
    state.base = base;
    let mut base_files = settled.files.merged;
    state.incoming_files.clear();
    for (path, value) in settled.files.take {
        match state.base_files.get(&path) {
            Some(was) => {
                base_files.insert(
                    path.clone(),
                    json!({"sha256": was.sha256, "size": was.size}),
                );
            }
            None => {
                base_files.remove(&path);
            }
        }
        let file = files::file_of(&value).unwrap_or_default();
        let was = settled
            .my_files
            .get(&path)
            .map_or_else(String::new, |mine| mine.sha256.clone());
        state.incoming_files.insert(
            path,
            IncomingFile {
                sha256: file.sha256,
                size: file.size,
                was,
            },
        );
    }
    state.base_files = files::from_values(&base_files);
    state.not_here = settled.applicable.not_here.into_iter().collect();
    state.categories = categories;
    state.locks.clone_from(&effective.locked_keys);
    state.organization = effective
        .organization()
        .and_then(|base| base.name.clone())
        .unwrap_or_default();
    state.organization_gone = effective.base.as_ref().is_some_and(|base| !base.available);
    state.profile_name.clone_from(&effective.profile.name);
    state.layer = effective.profile.layer;
    state.last_sync = now();
    state.problem.clear();
    state.seen_version = done.version;
    if let Some(from) = &done.merged_from {
        state.merged_from.clone_from(from);
        state.merged_count = done.incoming;
    } else if done.incoming > 0 || done.pushed > 0 {
        state.merged_from.clear();
        state.merged_count = 0;
    }
}

// ---------------------------------------------------------------------------
// The commands

/// What the user chose on the Sync page.
pub enum Start<'a> {
    /// This computer's settings as a new profile of that name; the Default
    /// profile takes them (and the name) while nothing was ever saved in
    /// it.
    NewProfile(&'a str),
    /// An existing profile's settings on this computer.
    Follow(&'a str),
}

/// `settings_sync_start`: turns sync on here with a profile, or follows
/// another one while it is on.
pub fn start(service: &Service, place: &Place, local: &Local, how: Start<'_>) -> Result<Value> {
    let account = account(service)?;
    let known = place.load();
    let (target, upload) = match how {
        Start::Follow(id) => (id.to_owned(), false),
        Start::NewProfile(name) => {
            let own = profile::profiles(service)?;
            let unused = own
                .iter()
                .find(|p| p.is_default && p.head_version == 0 && p.devices == 0);
            let made = match unused {
                Some(unused) if !own.iter().any(|p| p.id != unused.id && p.name == name) => {
                    profile::update(service, &unused.id, &json!({"name": name}))?
                }
                _ => profile::create(
                    service,
                    &json!({"name": name, "categories": catalogue::default_categories()}),
                )?,
            };
            (made.id, true)
        }
    };
    let name = if known.device_name.is_empty() {
        local.device_name.clone()
    } else {
        known.device_name
    };
    let mut device = profile::register(service, &local.device(&name, &target))?;
    if device.profile_id.as_deref() != Some(target.as_str()) {
        device = profile::update_device(service, &device.id, &json!({"profile_id": target}))?;
    }
    for _ in 0..MOST_TRIES {
        let was = place.load();
        let mut state = was.clone();
        let done = begin(service, place, local, &mut state, &account, &device, upload)?;
        if place.replace(&was, &mut state)? {
            return state_answer(service, &state, &done);
        }
        // Changed by another MitCad on this computer meanwhile.
    }
    Err(CloudError::invalid(
        "another MitCad on this computer is syncing the settings",
    ))
}

/// Starts from the profile `device` follows: this computer takes all of it,
/// or (`upload`, and a profile nobody saved in yet) gives it all it has.
fn begin(
    service: &Service,
    place: &Place,
    local: &Local,
    state: &mut State,
    account: &str,
    device: &Device,
    upload: bool,
) -> Result<Done> {
    let followed = device.profile_id.clone().unwrap_or_default();
    let effective = profile::effective(service, &followed)?;
    state.turn_off();
    state.on = true;
    state.service.clone_from(&service.address);
    state.account_id = account.to_owned();
    state.device_id.clone_from(&device.id);
    state.device_name.clone_from(&device.name);
    state.profile_id = followed;
    state.profile_name.clone_from(&effective.profile.name);
    state.categories = categories_of(&effective.profile);
    state.seen_version = effective.own_version;
    state.defaults_known = catalogue::CHANGED_DEFAULTS.len();
    if upload || effective.is_empty() {
        // The profile's settings as the base: every difference is this
        // computer's change.
        state.base = values::for_platform(
            &effective.values,
            &state.categories,
            &local.platform,
            &effective.locked_keys,
        )
        .values;
        state.base_files = effective.file_map();
    } else {
        // This computer's as the base: every difference is the profile's.
        state.base = with_defaults(
            values::from_app(&local.stored, &state.categories),
            &effective,
        );
        state.base_files = files::read(&local.folder, &state.categories);
        // The user's own library files are not removed by following a
        // profile that has none of them: they join it.
        let theirs = effective.file_map();
        state.base_files.retain(|path, _| theirs.contains_key(path));
    }
    round(service, place, local, state, effective)
}

/// `mine` with an entry for every key the profile sets, `null` where this
/// computer has the default.
fn with_defaults(mut mine: Values, effective: &Effective) -> Values {
    for key in effective.values.keys() {
        let plain = values::split_platform_key(key).map_or(key.as_str(), |(_, key)| key);
        mine.entry(plain.to_owned()).or_insert(Value::Null);
    }
    mine
}

/// What a round first asks about this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Nothing: it follows the profile of the last round.
    Nothing,
    /// Which profile it follows now (its row changed on the web). Reads
    /// only: registering again would tell every computer of a change.
    Followed,
    /// The service is told that it is here (at the application's start and
    /// after signing in), which answers the profile too.
    Register,
}

/// `settings_sync_run`: one round.
pub fn run(service: &Service, place: &Place, local: &Local, ask: Ask) -> Result<Value> {
    let was = place.load();
    let account = account(service)?;
    if !was.is_for(&service.address, &account) {
        return Err(off());
    }
    let mut state = was.clone();
    let result = run_on(service, place, local, &mut state, &account, ask);
    let done = match result {
        Ok(done) => done,
        Err(error) => {
            // Why, for the Sync page; the settings stay as they are.
            place.change(|state| {
                if state.on {
                    state.problem = problem_of(&error);
                }
            })?;
            return Err(error);
        }
    };
    if !place.replace(&was, &mut state)? {
        return Ok(json!({"again": true}));
    }
    state_answer(service, &state, &done)
}

fn problem_of(error: &CloudError) -> String {
    error.code().filter(|code| !code.is_empty()).map_or_else(
        || json!(error.class).as_str().unwrap_or("other").to_owned(),
        str::to_owned,
    )
}

fn run_on(
    service: &Service,
    place: &Place,
    local: &Local,
    state: &mut State,
    account: &str,
    ask: Ask,
) -> Result<Done> {
    let register = |state: &State| {
        profile::register(
            service,
            &local.device(&state.device_name, &state.profile_id),
        )
        .or_else(|error| {
            // The profile is gone: the Default one.
            if error.class == ErrorClass::NotFound {
                profile::register(service, &local.device(&state.device_name, ""))
            } else {
                Err(error)
            }
        })
    };
    let device = match ask {
        Ask::Nothing => None,
        Ask::Register => Some(register(state)?),
        Ask::Followed => match profile::devices(service)?.into_iter().find(|d| d.current) {
            Some(device) => Some(device),
            None => Some(register(state)?),
        },
    };
    let read = if device.is_some() {
        None
    } else {
        match profile::effective(service, &state.profile_id) {
            Ok(effective) => Some(effective),
            // The profile was deleted: the service moved this computer to
            // the Default one.
            Err(error) if error.class == ErrorClass::NotFound => None,
            Err(error) => return Err(error),
        }
    };
    let effective = match read {
        Some(effective) => effective,
        None => {
            let device = match device {
                Some(device) => device,
                None => register(state)?,
            };
            if device.profile_id.as_deref() != Some(state.profile_id.as_str()) {
                // Switched on the web: this computer takes the new
                // profile's settings; Undo goes back.
                let before = Followed {
                    id: state.profile_id.clone(),
                    name: state.profile_name.clone(),
                };
                let done = begin(service, place, local, state, account, &device, false)?;
                // No way back to a deleted profile.
                state.before = profile::effective(service, &before.id)
                    .is_ok()
                    .then_some(before);
                state.switched_changes = done.incoming;
                return Ok(done);
            }
            state.device_id.clone_from(&device.id);
            state.device_name.clone_from(&device.name);
            profile::effective(service, &state.profile_id)?
        }
    };
    round(service, place, local, state, effective)
}

fn state_answer(service: &Service, state: &State, done: &Done) -> Result<Value> {
    let mut answer = shown(service, state);
    answer["again"] = json!(false);
    answer["pushed"] = json!(done.pushed);
    answer["incoming"] = json!(done.incoming);
    answer["both"] = json!(done.both);
    answer["refused"] = json!(done.refused);
    Ok(answer)
}

/// The state as the application shows it.
fn shown(service: &Service, state: &State) -> Value {
    let account = session::account_id(service);
    let here = state.on && state.service == service.address;
    let mine = account.as_deref() == Some(state.account_id.as_str());
    let on = here && (mine || account.is_none());
    let locks: &[String] = if on { &state.locks } else { &[] };
    json!({
        "on": on,
        // On, but signed out: it goes on with the same account's sign-in.
        "paused": here && account.is_none(),
        "device_id": state.device_id, "device_name": state.device_name,
        "profile_id": state.profile_id, "profile_name": state.profile_name,
        "layer": state.layer, "categories": state.categories,
        "organization": state.organization, "organization_gone": state.organization_gone,
        "locks": locks, "locked": if on { locked_settings(state) } else { json!({}) },
        "own_shortcuts": state.own_shortcuts, "not_here": state.not_here.len(),
        "last_sync": state.last_sync, "problem": state.problem,
        "merged_from": state.merged_from, "merged_count": state.merged_count,
        "waiting": state.incoming.len() + state.incoming_files.len(),
        "before": state.before.as_ref().map(|before| json!({"id": before.id, "name": before.name})),
        "switched_changes": state.switched_changes,
    })
}

/// The settings the organization's profile locks, by key, with their names.
fn locked_settings(state: &State) -> Value {
    let mut out = Map::new();
    for key in state.base.keys().chain(state.incoming.keys()) {
        if is_locked(key, &state.locks)
            && let Some(rule) = catalogue::synced_rule(key)
        {
            out.insert(key.clone(), json!(rule.label));
        }
    }
    Value::Object(out)
}

/// `settings_sync_state`: no network.
pub fn state_json(place: &Place, service: &Service) -> Result<Value> {
    Ok(shown(service, &place.load()))
}

/// `settings_sync_profiles`: the profiles and computers of the account;
/// nothing of this computer's settings is sent.
pub fn profiles(service: &Service) -> Result<Value> {
    account(service)?;
    Ok(json!({"profiles": profile::profiles(service)?, "devices": profile::devices(service)?}))
}

/// `settings_sync_preview`: what following a profile, or basing one's own
/// on an organization's, would change here. Reads only.
pub fn preview(
    service: &Service,
    place: &Place,
    local: &Local,
    profile_id: &str,
    base_id: Option<&str>,
    clear_base: bool,
) -> Result<Value> {
    account(service)?;
    let state = place.load();
    let mut effective = profile::effective(service, profile_id)?;
    if base_id.is_some() || clear_base {
        let own = profile::own_document(service, profile_id, effective.own_version)?;
        let under = base_id
            .map(|id| profile::effective(service, id))
            .transpose()?;
        let kept = effective.profile.clone();
        effective = profile::resolve(&own, profile_id, under.as_ref());
        effective.profile = kept;
    }
    let categories = categories_of(&effective.profile);
    let locks = &effective.locked_keys;
    let theirs = values::for_platform(&effective.values, &categories, &local.platform, locks);
    let mine = values::from_app(&local.stored, &categories);
    let alike = Likeness::new(&local.platform, &[&mine, &theirs.values]);
    let keys: BTreeSet<&String> = mine.keys().chain(theirs.values.keys()).collect();
    let mut changes = Vec::new();
    // Following a profile nobody saved in yet gives it this computer's
    // settings: nothing changes here.
    let empty = base_id.is_none() && !clear_base && effective.is_empty();
    for key in keys {
        let (from, to) = (
            mine.get(key).unwrap_or(&Value::Null),
            theirs.values.get(key).unwrap_or(&Value::Null),
        );
        if empty || alike.same(key, from, to) || theirs.not_here.contains(key) {
            continue;
        }
        let Some(rule) = catalogue::synced_rule(key) else {
            continue;
        };
        changes.push(json!({
            "key": key, "label": local.label(key), "category": rule.category,
            "from": from, "to": to, "restart": rule.restart, "locked": is_locked(key, locks),
        }));
    }
    let my_files = files::read(&local.folder, &categories);
    for (path, file) in effective.file_map() {
        let have = my_files.get(&path);
        if empty || !files::usable(&path, &categories) || have == Some(&file) {
            continue;
        }
        changes.push(json!({
            "file": path.rsplit('/').next().unwrap_or(&path).trim_end_matches(".json"),
            "category": catalogue::file_category(&path), "replaces": have.is_some(),
            "restart": false, "locked": is_locked(&path, locks),
        }));
    }
    let restart = changes.iter().filter(|c| c["restart"] == true).count();
    Ok(json!({
        "profile": effective.profile, "empty": empty, "changes": changes, "restart": restart,
        "organization": effective.organization().and_then(|base| base.name.clone()),
        "not_here": theirs.not_here.len(), "on": state.on,
    }))
}

/// `settings_sync_changed`: whether this computer's settings differ from
/// what was last synced; no network. `with_files` also reads the library
/// folder.
pub fn changed(place: &Place, local: &Local, with_files: bool) -> Result<Value> {
    let state = place.load();
    if !state.on {
        return Ok(json!({"changed": false, "waiting": false}));
    }
    let mine = values::from_app(&local.stored, &state.categories);
    let null = Value::Null;
    let alike = Likeness::new(&local.platform, &[&state.base, &mine]);
    let differs = state
        .base
        .keys()
        .chain(mine.keys())
        .filter(|key| !state.incoming.contains_key(*key))
        .any(|key| {
            !alike.same(
                key,
                state.base.get(key).unwrap_or(&null),
                mine.get(key).unwrap_or(&null),
            )
        });
    let files = with_files && {
        let here = files::read(&local.folder, &state.categories);
        here != state.base_files && state.incoming_files.is_empty()
    };
    Ok(json!({
        "changed": differs || files,
        "waiting": !state.incoming.is_empty() || !state.incoming_files.is_empty(),
    }))
}

/// `settings_at_default`: the settings of `values` stored at their default,
/// which are as good as not stored. No network.
pub fn at_default(local: &Local) -> Value {
    let all: Vec<String> = catalogue::CATEGORIES
        .iter()
        .map(|category| category.id.to_owned())
        .collect();
    let mine = values::from_app(&local.stored, &all);
    let alike = Likeness::new(&local.platform, &[&mine]);
    let keys: Vec<&String> = mine
        .iter()
        .filter(|(key, value)| alike.is_default(key, value))
        .map(|(key, _)| key)
        .collect();
    json!({"keys": keys})
}

/// `settings_sync_take`: what the application writes now (`apply`: the
/// stored form by key, `null` for the default), the profile's files put in
/// the library folder, and the locked settings changed here that go back
/// (`refused`, by name). No network.
pub fn take(place: &Place, local: &Local) -> Result<Value> {
    let _held = hold();
    let mut state = State::load(&place.path);
    if !state.on {
        return Ok(json!({"apply": {}, "refused": [], "restart": [], "files": 0}));
    }
    let null = Value::Null;
    let stored = |key: &str| local.stored.get(key).unwrap_or(&null);
    let encoded = |key: &str| -> Value {
        catalogue::synced_rule(key)
            .and_then(|rule| values::encode(rule, stored(key)))
            .unwrap_or(Value::Null)
    };
    let mut apply = Map::new();
    let mut restart = Vec::new();
    let mut names = Vec::new();
    let incoming = std::mem::take(&mut state.incoming);
    let mine = values::from_app(&local.stored, &state.categories);
    let coming: Values = incoming
        .iter()
        .map(|(key, next)| (key.clone(), next.value.clone()))
        .collect();
    let alike = Likeness::new(&local.platform, &[&state.base, &mine, &coming]);
    for (key, next) in incoming {
        let Some(rule) = catalogue::synced_rule(&key) else {
            continue;
        };
        let locked = is_locked(&key, &state.locks);
        if !locked && !alike.same(&key, &encoded(&key), &next.was) {
            continue; // changed here since: the next round settles it
        }
        let Some(mut value) = values::decode(rule, &next.value, stored(&key)) else {
            continue;
        };
        if value.is_null() {
            value = values::stored_default(&key, &local.platform);
        }
        // As this computer will read it back.
        state.base.insert(
            key.clone(),
            values::encode(rule, &value).unwrap_or(Value::Null),
        );
        if rule.restart {
            restart.push(json!(rule.label));
        }
        names.push(json!(local.label(&key)));
        apply.insert(key, value);
    }
    let mut refused = Vec::new();
    let mut back: Vec<String> = Vec::new();
    for key in state.base.keys().chain(mine.keys()) {
        if !is_locked(key, &state.locks) || apply.contains_key(key) || back.contains(key) {
            continue;
        }
        // Its default changed since the last round: the next one settles it.
        let mut since = catalogue::CHANGED_DEFAULTS
            .iter()
            .skip(state.defaults_known);
        if since.any(|row| row.0 == key.as_str()) {
            continue;
        }
        let kept = state.base.get(key).unwrap_or(&null);
        if !alike.same(key, kept, mine.get(key).unwrap_or(&null))
            && let Some(rule) = catalogue::synced_rule(key)
            && let Some(value) = values::decode(rule, kept, stored(key))
        {
            refused.push(json!(rule.label));
            back.push(key.clone());
            apply.insert(key.clone(), value);
        }
    }
    let mut written = 0usize;
    let incoming_files = std::mem::take(&mut state.incoming_files);
    for (path, next) in incoming_files {
        if local.folder.as_os_str().is_empty() || !files::usable(&path, &state.categories) {
            continue;
        }
        if files::hash_at(&local.folder, &path) != next.was {
            continue; // changed here since
        }
        if next.sha256.is_empty() {
            if std::fs::remove_file(files::place(&local.folder, &path)).is_ok() {
                written += 1;
            }
            state.base_files.remove(&path);
            continue;
        }
        let waiting = files::staged(&place.path, &next.sha256);
        let Ok(data) = std::fs::read(&waiting) else {
            continue; // fetched again by the next round
        };
        if sha256_hex(&data) != next.sha256 {
            continue;
        }
        if files::write(&local.folder, &path, &data).is_err() {
            continue; // tried again by the next round
        }
        written += 1;
        state.base_files.insert(
            path,
            files::FileRef {
                sha256: next.sha256,
                size: next.size,
            },
        );
    }
    clear_staged(&place.path);
    state.save(&place.path)?;
    Ok(
        json!({"apply": apply, "names": names, "restart": restart, "refused": refused, "files": written}),
    )
}

/// The staged files are taken or outdated: the next round fetches what it
/// needs again.
fn clear_staged(state: &Path) {
    let Ok(entries) = std::fs::read_dir(state.with_extension("files")) else {
        return;
    };
    for entry in entries.flatten() {
        let _ = std::fs::remove_file(entry.path());
    }
}

/// `settings_sync_stop`: off on this computer. Its settings stay as they
/// are, the profile stays in MitCad Cloud; no network.
pub fn stop(place: &Place) -> Result<Value> {
    place.change(State::turn_off)?;
    clear_staged(&place.path);
    Ok(json!({"on": false}))
}

/// `settings_sync_options`: this platform's own shortcuts; no network.
pub fn options(place: &Place, own_shortcuts: bool) -> Result<Value> {
    place.change(|state| state.own_shortcuts = own_shortcuts)?;
    Ok(json!({"own_shortcuts": own_shortcuts}))
}

/// `settings_sync_device`: this computer's name in the profiles' lists.
pub fn rename_device(service: &Service, place: &Place, name: &str) -> Result<Value> {
    let state = place.load();
    if !state.is_for(&service.address, &account(service)?) {
        return Err(off());
    }
    let device = profile::update_device(service, &state.device_id, &json!({"name": name.trim()}))?;
    place.change(|state| state.device_name.clone_from(&device.name))?;
    Ok(json!({"device_name": device.name}))
}

/// `settings_sync_edit`: a profile renamed, copied, deleted, based on an
/// organization's or not, its categories, or made the Default.
pub fn edit(service: &Service, place: &Place, command: &Value) -> Result<Value> {
    use crate::api::{optional, strings, text};
    let on_account = account(service)?;
    let id = text(command, "profile_id")?;
    let action = text(command, "action")?;
    let mut answer = match action {
        "rename" => {
            json!({"profile": profile::update(service, id, &json!({"name": text(command, "name")?.trim()}))?})
        }
        // Duplicate, and Copy to My Profiles of an organization's.
        "copy" => {
            let body = json!({"name": text(command, "name")?.trim(), "copy_from": id});
            json!({"profile": profile::create(service, &body)?})
        }
        "delete" => {
            profile::delete(service, id)?;
            json!({"deleted": id})
        }
        "base" => {
            let body = match optional(command, "base_id") {
                Some(base) => json!({"base_id": base}),
                None => json!({"clear_base": true}),
            };
            json!({"profile": profile::update(service, id, &body)?})
        }
        "categories" => {
            let chosen: Vec<String> = strings(command, "categories")
                .into_iter()
                .filter(|id| catalogue::CATEGORIES.iter().any(|c| c.id == id))
                .collect();
            json!({"profile": profile::update(service, id, &json!({"categories": chosen}))?})
        }
        "default" => {
            json!({"profile": profile::update(service, id, &json!({"make_default": true}))?})
        }
        other => {
            return Err(CloudError::invalid(format!(
                "not a change of a settings profile: {other}"
            )));
        }
    };
    // The next round follows from the changed profile.
    let state = place.load();
    answer["followed"] =
        json!(state.is_for(&service.address, &on_account) && state.profile_id == id);
    Ok(answer)
}

/// `settings_sync_watch`: hears the changes of the profile followed and of
/// this computer live.
pub fn watch(service: &Service, place: &Place) -> Result<Value> {
    let state = place.load();
    if !state.is_for(&service.address, &account(service)?) || state.profile_id.is_empty() {
        events::stop_for(Watching::Settings, service);
        return Ok(json!({"watching": false}));
    }
    events::watch_for(
        Watching::Settings,
        service,
        std::slice::from_ref(&state.profile_id),
    )?;
    Ok(json!({"watching": true}))
}

/// `settings_sync_events`: what arrived since the last call, reduced to
/// what to do: `run` a round, asking which profile this computer follows when a
/// computer's row changed (`followed`).
/// No network.
pub fn events(service: &Service) -> Result<Value> {
    let polled = events::poll_for(Watching::Settings, service);
    let has = |prefix: &str| polled.events.iter().any(|e| e.kind.starts_with(prefix));
    let followed = has("sync.device.") || has("sync.profile.deleted");
    Ok(json!({
        "watching": polled.watching, "connected": polled.connected,
        "run": followed || has("sync.profile."), "followed": followed,
    }))
}
