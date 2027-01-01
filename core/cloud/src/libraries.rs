// SPDX-License-Identifier: MIT
//! The Community library of MitCad Cloud (mitcad#2776; the service's
//! mitcad-cloud#89, `api/openapi.yaml` tag `libraries`): the curated tree
//! of groups and its search by name and synonyms, the catalogue's
//! components by group or words, a library's versions with their review
//! states, its curated placement, what a new version changes against the
//! last approved one, sending a library of one's own as a new version
//! (in review), and a version fetched into the library cache when one of
//! its components is inserted.
//!
//! A library is the unit sent, not a design: its folder (a library of
//! one's own, `mitcad-library.json` with its designs and previews) is
//! copied into a working copy of a MitCad Cloud project kept for it on
//! this computer (`stage`), uploaded there, and the project's files are
//! sent as a version. The version is in review: nobody else sees it until
//! a curator approves it; a rejection gives the curator's reason, also
//! per component. Publish Design to MitCad Cloud is different: it makes a
//! design a project of its own at once (`crate::publish`).
//!
//! The catalogue, the tree, a library's page and its placement are public:
//! their calls go without a sign-in, or with the account's (as the
//! community's, [`crate::community::public`]). Sending a version needs an
//! account. A fetched version becomes a commit of the library cache's
//! clone of its address (`<service>/libraries/<id>`,
//! `mitcad_vcs::library::LibraryCache::keep_snapshot`), so the component
//! is pinned in the design as every library component is.
//!
//! MitCad's own libraries for Pro and Enterprise subscribers (mitcad#6093;
//! the service's mitcad-cloud#172): their pictures and metadata are public
//! and listed when the search asks (`subscriber`); each version has its
//! access level, and only a subscription that covers it downloads it. The
//! service alone decides that, before any file: its refusal is the class
//! `subscription_required`. A version in the library cache is answered from
//! there and never asked about, whatever became of the subscription.
//!
//! A version may need a newer MitCad (mitcad#7272, its manifest's
//! `min_mitcad`): it is listed with what it needs and not downloaded, and
//! the newest version that this MitCad can use is the one offered
//! ([`offer`]). The service's list of versions does not give the field: it
//! is read from the version's manifest, which comes without the files.
//!
//! The curated placement of a library got is kept beside its clone
//! (mitcad#6930, `mitcad_vcs::library::placement`), so its components stay
//! in the groups the catalogue lists them in, also offline.
//!
//! The JSON commands (`core/model-api/src/reference/linked-designs.md`, "Library Manager
//! and the Community library"): `community_groups`, `library_components`,
//! `library_info`, `my_libraries`, `library_placement`, `library_changes`,
//! `library_views`, `library_submit` and `community_library_fetch`. A web page's link to a
//! component (`mitcad://library/insert`, [`crate::link`], mitcad#6182) is
//! looked up by [`link_target`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use mitcad_vcs::library::edit::{place_text, submit_problems};
use mitcad_vcs::library::index::LIBRARY_INDEX;
use mitcad_vcs::library::manifest::{LIBRARY_MANIFEST, Manifest, read_json};
use mitcad_vcs::library::needs::{NeedsMitcad, needs_json, newer_json, unread_note};
use mitcad_vcs::library::placement::Placement;
use mitcad_vcs::library::regions::{Region, regions_of_standards};
use mitcad_vcs::library::snapshot::is_closed;
use mitcad_vcs::library::units::{UnitSystem, unit_system_from_signs};
use mitcad_vcs::library::{LibraryCache, LibraryRepo};
use mitcad_vcs::remote::Control;
use serde_json::{Value, json};

use crate::community::{has_account, json_of, public};
use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Service, encode};
use crate::library_views;
use crate::session;
use crate::turns;
use crate::types::Role;
use crate::workcopy::{self, Origin, WorkingCopy};

/// The longest search text the catalogue and the tree take.
pub const MAX_QUERY: usize = 100;
/// A page's most components (the service's maximum).
pub const MAX_LIMIT: u32 = 48;
/// The largest file of a library version downloaded.
const MAX_FILE: u64 = 64 << 20;

pub(crate) fn text<'a>(command: &'a Value, name: &str) -> Option<&'a str> {
    command
        .get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub(crate) fn needed<'a>(command: &'a Value, name: &str) -> Result<&'a str> {
    text(command, name).ok_or_else(|| CloudError::invalid(format!("the command needs \"{name}\"")))
}

/// Whether `id` is a library's id in the Community library: 2 to 64 of
/// `a-z`, `0-9` and `-`, as manifests have them.
pub fn is_library(id: &str) -> bool {
    (2..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether `id` is a component's id as the service takes it: 1 to 64
/// letters, digits, `.`, `_` and `-`, starting with a letter or digit.
pub fn is_component(id: &str) -> bool {
    id.len() <= 64
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Whether `text` names a library's version as the service takes it: one
/// to four numbers of at most nine digits (`2.0.0`, also `v2.0.0`), and a
/// label after `-` (`2.0.0-rc1`), 1 to 40 letters, digits, `.` and `-`
/// starting with a letter or digit.
pub fn is_version(text: &str) -> bool {
    let text = text.strip_prefix('v').unwrap_or(text);
    let (numbers, label) = match text.split_once('-') {
        Some((numbers, label)) => (numbers, Some(label)),
        None => (text, None),
    };
    numbers.split('.').count() <= 4
        && numbers
            .split('.')
            .all(|n| (1..=9).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
        && label.is_none_or(|label| {
            label.len() <= 40
                && label.starts_with(|c: char| c.is_ascii_alphanumeric())
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        })
}

/// A library's id as a path segment ([`is_library`]).
pub(crate) fn library_segment(id: &str) -> Result<String> {
    if is_library(id) {
        Ok(id.to_owned())
    } else {
        Err(CloudError::invalid("not a library of MitCad Cloud"))
    }
}

/// A version (`1.2.0`) as a path segment.
fn version_segment(version: &str) -> Result<String> {
    if !version.is_empty()
        && version.len() <= 64
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+' | b'_'))
    {
        Ok(encode(version))
    } else {
        Err(CloudError::invalid("not a version of a library"))
    }
}

/// The address a fetched library is known by in designs and in the
/// library cache: `<service>/libraries/<id>`.
pub fn library_url(service: &Service, library: &str) -> String {
    format!("{}/libraries/{library}", service.address)
}

/// What the groups' components are counted under: the choices of the
/// pickers' Units and Standards filters, None for all.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GroupChoice {
    pub units: Option<UnitSystem>,
    pub region: Option<Region>,
}

impl GroupChoice {
    /// A command's `units` and `region`; a name that is no choice of the
    /// filter counts all.
    fn of(command: &Value) -> Self {
        Self {
            units: text(command, "units").and_then(UnitSystem::named),
            region: text(command, "region").and_then(Region::named),
        }
    }
}

/// `GET /community-groups`: the curated tree, or with `q` the groups whose
/// name or synonyms hold it. Beside them `subscriber_libraries_shown`
/// (mitcad#6093, the service's mitcad-cloud#177): whether the application
/// shows the caller the Pro and Enterprise libraries at all; false when the
/// service does not say it.
///
/// With a `choice` (mitcad#7833; the query's `unit_system` and
/// `standards_region`, mitcad-cloud#225) a service that can count under it
/// gives each group `components_shown` beside `components`; one that cannot
/// leaves it out.
pub fn groups(service: &Service, q: &str, choice: GroupChoice) -> Result<Value> {
    let q: String = q.trim().chars().take(MAX_QUERY).collect();
    let mut query = Vec::new();
    if !q.is_empty() {
        query.push(format!("q={}", encode(&q)));
    }
    match choice.units {
        Some(UnitSystem::Metric) => query.push("unit_system=metric".to_owned()),
        Some(UnitSystem::Inch) => query.push("unit_system=inch".to_owned()),
        Some(UnitSystem::Both) | None => {}
    }
    if let Some(region) = choice.region.filter(|r| *r != Region::International) {
        query.push(format!("standards_region={}", region.name()));
    }
    let path = if query.is_empty() {
        "community-groups".to_owned()
    } else {
        format!("community-groups?{}", query.join("&"))
    };
    let mut tree: Value = public(service, &path, json_of)?;
    if let Some(tree) = tree.as_object_mut() {
        let shown = tree.get(LIBRARIES_SHOWN).and_then(Value::as_bool) == Some(true);
        tree.insert(LIBRARIES_SHOWN.to_owned(), json!(shown));
    }
    Ok(tree)
}

/// The field of the groups' answer that shows the caller the Pro and
/// Enterprise libraries.
const LIBRARIES_SHOWN: &str = "subscriber_libraries_shown";

/// What the catalogue is asked: words, a group (its id or path), a
/// library, a page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComponentSearch {
    pub text: String,
    pub category: String,
    pub library: String,
    /// MitCad's Pro and Enterprise libraries too (mitcad#6093); without it
    /// the service lists the open ones only.
    pub subscriber: bool,
    pub cursor: String,
    pub limit: u32,
}

impl ComponentSearch {
    /// `library-components?q=…&category=…&limit=24`.
    pub fn path(&self) -> String {
        let mut query = Vec::new();
        let text: String = self.text.trim().chars().take(200).collect();
        if !text.is_empty() {
            query.push(format!("q={}", encode(&text)));
        }
        let category: String = self.category.trim().chars().take(200).collect();
        if !category.is_empty() {
            query.push(format!("category={}", encode(&category)));
        }
        if !self.library.is_empty() {
            query.push(format!("library={}", encode(&self.library)));
        }
        if self.subscriber {
            query.push("subscriber=true".to_owned());
        }
        let limit = if self.limit == 0 {
            24
        } else {
            self.limit.min(MAX_LIMIT)
        };
        query.push(format!("limit={limit}"));
        if !self.cursor.is_empty() {
            query.push(format!("cursor={}", encode(&self.cursor)));
        }
        format!("library-components?{}", query.join("&"))
    }
}

/// A card's `unit_system` (mitcad#7713): the service's word when its cards
/// have one, else the clear signs a card has: its standard, its tags and
/// its groups' names, as a library's component without the field; null when
/// not known. (A card does not say that its component is piping but by
/// those words.)
fn mark_unit_system(card: &mut Value) {
    if card["unit_system"]
        .as_str()
        .and_then(UnitSystem::named)
        .is_some()
    {
        return;
    }
    let system = unit_system_from_signs(
        card["standard"].as_str(),
        card["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str),
        [&card["category"], &card["group"]["path"]]
            .into_iter()
            .filter_map(Value::as_str),
    );
    card["unit_system"] = json!(system);
}

/// A card's `standards_regions` (mitcad#7833): the service's list when its
/// cards have one (the regions this MitCad knows of it; an empty one: not
/// known), else what the card's standard names; null when not known.
fn mark_standards_regions(card: &mut Value) {
    let given = card["standards_regions"].as_array();
    let untold = given.is_some_and(Vec::is_empty);
    let known: Vec<Region> = given
        .into_iter()
        .flatten()
        .filter_map(|one| one.as_str().and_then(Region::named))
        .collect();
    let regions = if known.is_empty() && !untold {
        regions_of_standards(card["standard"].as_str())
    } else {
        Some(known).filter(|known| !known.is_empty())
    };
    card["standards_regions"] = json!(regions);
}

/// `GET /library-components`: one page of the catalogue.
pub fn components(service: &Service, search: &ComponentSearch) -> Result<Value> {
    let mut page: Value = public(service, &search.path(), json_of)?;
    if page["next_cursor"].as_str().is_some_and(str::is_empty) {
        page["next_cursor"] = Value::Null;
    }
    let cards = page.get_mut("items").and_then(Value::as_array_mut);
    for card in cards.into_iter().flatten().filter(|card| card.is_object()) {
        mark_unit_system(card);
        mark_standards_regions(card);
    }
    Ok(page)
}

/// `GET /libraries/{ref}`: the library's page, with its versions and their
/// review states as the caller may see them.
pub fn library(service: &Service, library: &str) -> Result<Value> {
    public(
        service,
        &format!("libraries/{}", library_segment(library)?),
        json_of,
    )
}

/// The access level of a version, a card or a page (mitcad#6093);
/// `everyone` for a service that names none.
pub(crate) fn access_of(value: &Value) -> &str {
    value["access"].as_str().unwrap_or("everyone")
}

/// Whether a subscription of level `have` ("" none) opens a version of
/// level `need`: Enterprise includes the Pro libraries.
fn covers(have: &str, need: &str) -> bool {
    match need {
        "pro" => is_closed(have),
        "enterprise" => have == "enterprise",
        _ => true,
    }
}

/// The level of the account's subscription in force: "" for none, also
/// signed out; None when the service did not say.
pub(crate) fn subscription_level(service: &Service) -> Option<String> {
    if !has_account(service) {
        return Some(String::new());
    }
    match session::with_api(service, |api| api.get_json("account/subscription")) {
        Ok(record) if record["active"].as_bool() == Some(true) => {
            Some(record["level"].as_str().unwrap_or("").to_owned())
        }
        Ok(_) => Some(String::new()),
        // The subscriptions are off.
        Err(error) if error.class == ErrorClass::NotFound => Some(String::new()),
        Err(_) => None,
    }
}

/// Marks each version of a library's page with `can_fetch` (mitcad#6093):
/// whether the caller may download it; null when it is not known (the
/// download then says). The page itself says so of its current version
/// only, so that the account's subscription is asked (once, `level`) for a
/// version that does not follow from it.
pub(crate) fn mark_fetchable(page: &mut Value, level: impl Fn() -> Option<String>) {
    let shown = if page["current"].is_object() {
        access_of(&page["current"]).to_owned()
    } else {
        access_of(page).to_owned()
    };
    let allowed = page["can_fetch"].as_bool();
    let manages = page["can_manage"].as_bool() == Some(true);
    let mut asked: Option<Option<String>> = None;
    for version in page["versions"].as_array_mut().into_iter().flatten() {
        let need = access_of(version).to_owned();
        let opened = is_closed(&shown) && allowed == Some(true) && covers(&shown, &need);
        let fetch = if !is_closed(&need) || manages || opened {
            Some(true)
        } else if is_closed(&shown) && allowed == Some(false) && covers(&need, &shown) {
            Some(false)
        } else {
            asked
                .get_or_insert_with(&level)
                .as_deref()
                .map(|have| covers(have, &need))
        };
        version["can_fetch"] = json!(fetch);
    }
}

/// The newest version sent and its review, from a library's page: its
/// `version`, `state` (`in_review`, `approved` or `rejected`), the
/// curator's `reason` and the components a rejection names (`rejected`).
pub fn newest_review(library: &Value) -> Value {
    let Some(newest) = library["versions"].as_array().and_then(|v| v.first()) else {
        return Value::Null;
    };
    json!({
        "version": newest["version"],
        "state": newest["state"].as_str().unwrap_or("approved"),
        "reason": newest["review_reason"].as_str().unwrap_or(""),
        "rejected": newest["rejected_components"].as_array().cloned().unwrap_or_default(),
        "created_at": newest["created_at"],
        "reviewed_at": newest["reviewed_at"],
    })
}

/// The newest approved version's name, from a library's page ("" none).
pub fn approved_version(library: &Value) -> String {
    if let Some(current) = library["current"]["version"].as_str() {
        return current.to_owned();
    }
    library["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| v["state"].as_str().is_none_or(|s| s == "approved"))
        .and_then(|v| v["version"].as_str())
        .unwrap_or("")
        .to_owned()
}

/// The `min_mitcad` of the versions read, by the library's address, the
/// version, and when and how large it was sent: a version never changes.
fn oldest_known() -> &'static Mutex<BTreeMap<String, String>> {
    static KNOWN: OnceLock<Mutex<BTreeMap<String, String>>> = OnceLock::new();
    KNOWN.get_or_init(Mutex::default)
}

/// What is asked of a library's versions while the one to offer is looked
/// for.
struct Versions<'a> {
    service: &'a Service,
    library: &'a str,
    /// Its name for people.
    name: String,
    /// The library cache, whose versions are read there.
    cache: Option<LibraryCache>,
    /// The file lists read, by version, for the download that follows.
    read: BTreeMap<String, Value>,
}

impl Versions<'_> {
    /// The oldest MitCad that can use `version`, an entry of the library's
    /// page: as the service gives it, else of the version in the library
    /// cache, else of its manifest at the service, without its files. Empty
    /// when it names none, or when it is not known.
    fn oldest(&mut self, version: &Value) -> String {
        if let Some(given) = version["min_mitcad"].as_str() {
            return given.to_owned();
        }
        let Some(name) = version["version"].as_str() else {
            return String::new();
        };
        let url = library_url(self.service, self.library);
        let key = format!(
            "{url} {name} {} {}",
            version["created_at"], version["size_bytes"]
        );
        let lock = || oldest_known().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(known) = lock().get(&key) {
            return known.clone();
        }
        let kept = self
            .cache
            .as_ref()
            .and_then(|cache| cache.kept_snapshot(&url, name))
            .map(|kept| kept.manifest.min_mitcad);
        let oldest = match kept {
            Some(oldest) => oldest,
            // Not read (offline, a subscriber's): nothing is stopped by it;
            // the download then says.
            None => match snapshot(self.service, self.library, name) {
                Ok(read) => {
                    let oldest = manifest_text(&read["manifest"]["min_mitcad"]);
                    self.read.insert(name.to_owned(), read);
                    oldest
                }
                Err(_) => return String::new(),
            },
        };
        lock().insert(key, oldest.clone());
        oldest
    }
}

/// A manifest's version field as text; one of another form as what it is.
fn manifest_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Number(number) => format!("{number} (a number)"),
        other => other.to_string(),
    }
}

/// The version of a library that this MitCad would get.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Offer {
    /// The newest approved version that this MitCad can use and the caller
    /// may download, "" for none.
    version: String,
    /// What the newest version needs when none can be used.
    needs: Option<NeedsMitcad>,
    /// What the newest version needs when an older one is offered.
    newer: Option<NeedsMitcad>,
    /// The versions whose `min_mitcad` is no version, for the log.
    notes: Vec<String>,
}

/// A library's name for people as its page gives it, else its id.
fn page_name(page: &Value, library: &str) -> String {
    page["name"]
        .as_str()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(library)
        .to_owned()
}

/// Whether Insert from Library offers a version of a library's page:
/// approved, and not hidden as broken.
fn is_offered(version: &Value) -> bool {
    version["state"].as_str().is_none_or(|s| s == "approved")
        && version["hidden"].as_bool() != Some(true)
}

/// Marks the versions of a library's page, newest first, with what they need
/// (`needs_mitcad`, null for nothing) down to the first that this MitCad can
/// use and the caller may download, and says which one that is. The older
/// ones are not asked for.
fn offer(page: &mut Value, versions: &mut Versions<'_>) -> Offer {
    let mut offer = Offer::default();
    let mut newest = None;
    for version in page["versions"].as_array_mut().into_iter().flatten() {
        version["needs_mitcad"] = Value::Null;
        // One for subscribers that the caller has no subscription for says
        // so itself (mitcad#6093).
        if !offer.version.is_empty()
            || !is_offered(version)
            || version["can_fetch"].as_bool() == Some(false)
        {
            continue;
        }
        let oldest = versions.oldest(version);
        if let Some(note) = unread_note(&versions.name, &oldest)
            && !offer.notes.contains(&note)
        {
            offer.notes.push(note);
        }
        match NeedsMitcad::of(&versions.name, &oldest) {
            Some(needs) => {
                version["needs_mitcad"] = needs.json();
                newest.get_or_insert(needs);
            }
            None => {
                version["version"]
                    .as_str()
                    .unwrap_or_default()
                    .clone_into(&mut offer.version);
            }
        }
    }
    if offer.version.is_empty() {
        offer.needs = newest;
    } else {
        offer.newer = newest;
    }
    offer
}

/// The version of a library's page (its versions marked by
/// [`mark_fetchable`]) that this MitCad would get, as `library_info` offers
/// it; "" for none. With it its file list, when that was read for this.
pub(crate) fn usable_version(
    service: &Service,
    library: &str,
    page: &mut Value,
    cache: &LibraryCache,
) -> (String, Option<Value>) {
    let mut versions = Versions {
        service,
        library,
        name: page_name(page, library),
        cache: Some(cache.clone()),
        read: BTreeMap::new(),
    };
    let version = offer(page, &mut versions).version;
    let read = versions.read.remove(&version);
    (version, read)
}

/// The refusal of a version for a newer MitCad, before anything of it is
/// downloaded.
fn needs_newer(needs: &NeedsMitcad) -> CloudError {
    CloudError::new(ErrorClass::NeedsMitcad, needs.reason())
        .with_detail(json!({"library": needs.library, "mitcad": needs.mitcad}))
}

/// `GET /libraries/{ref}/placement`: where the library's categories went
/// in the Community tree; a library never approved has none.
pub fn placement(service: &Service, library: &str) -> Result<Value> {
    let path = format!("libraries/{}/placement", library_segment(library)?);
    match public(service, &path, json_of) {
        Err(error) if error.class == ErrorClass::NotFound => {
            Ok(json!({"library": library, "version": "", "items": []}))
        }
        other => other,
    }
}

/// Keeps a placement read (mitcad#6930) beside the library's clone in the
/// library cache `cache`, so that its components stay in the curated groups
/// once it is got: whether it changed what was kept; None when it was not
/// kept, what was kept before standing.
fn keep_placement(
    cache: &LibraryCache,
    service: &Service,
    library: &str,
    answer: &Value,
) -> Option<bool> {
    let placement = Placement::of_answer(answer)?;
    cache
        .keep_placement(&library_url(service, library), &placement)
        .ok()
}

/// `library_placement`: the placement; with `cache`, the library cache's
/// folder, it is kept there too, `changed` telling whether the groups of the
/// library's components changed.
fn placement_command(service: &Service, command: &Value) -> Result<Value> {
    let library = needed(command, "library")?;
    let mut answer = placement(service, library)?;
    if let Some(cache) = text(command, "cache") {
        let kept = keep_placement(&LibraryCache::new(cache), service, library, &answer);
        answer["changed"] = json!(kept == Some(true));
    }
    Ok(answer)
}

/// `GET /libraries/{ref}/versions/{version}`: a version's manifest and
/// files (`latest`: the current approved one).
pub fn snapshot(service: &Service, library: &str, version: &str) -> Result<Value> {
    let path = format!(
        "libraries/{}/versions/{}",
        library_segment(library)?,
        version_segment(version)?
    );
    public(service, &path, json_of)
}

/// What a link names that the service does not have, by `code`
/// (`library_missing`, `version_missing`, `component_missing`), which the
/// app says in words.
fn missing(code: &str, message: &str) -> CloudError {
    CloudError::new(ErrorClass::NotFound, message).with_detail(json!({"code": code}))
}

/// `link_target` of `mitcad://library/insert` (mitcad#6182): the component
/// a web page's link names, looked up in the library's page and in the
/// manifest of that version, without a sign-in; none of the library's files
/// is fetched. `target` has `kind` `library_component`, `title` (the
/// component's name), `author` (the publisher's), the `library` (`key`,
/// `name`, its `versions` as `library_info` lists them), the `component` as
/// the catalogue's card gives one, at the link's version, and the link's
/// `version`, `row` (null without one) and `copy`. Whether the version has
/// that row shows once its files are here: the table is in the design.
pub fn link_target(
    service: &Service,
    library: &str,
    version: &str,
    component: &str,
    row: Option<&str>,
    copy: bool,
) -> Result<Value> {
    let gone = |error: CloudError, code: &str, message: &str| match error.class {
        ErrorClass::NotFound | ErrorClass::Forbidden => missing(code, message),
        _ => error,
    };
    let mut page = self::library(service, library).map_err(|error| {
        gone(
            error,
            "library_missing",
            "the library is not in the Community library",
        )
    })?;
    // Only what Insert from Library offers: approved, and not hidden as
    // broken.
    let offered = page["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| v["version"].as_str() == Some(version) && is_offered(v))
        .cloned();
    let no_version = "the Community library does not offer that version of the library";
    let Some(offered) = offered else {
        return Err(missing("version_missing", no_version));
    };
    let snapshot = snapshot(service, library, version)
        .map_err(|error| gone(error, "version_missing", no_version))?;
    let manifest: Manifest =
        serde_json::from_value(snapshot["manifest"].clone()).map_err(|_| {
            // One for a newer MitCad may have what this one cannot read.
            let oldest = manifest_text(&snapshot["manifest"]["min_mitcad"]);
            if let Some(needs) = NeedsMitcad::of(&page_name(&page, library), &oldest) {
                return needs_newer(&needs);
            }
            CloudError::new(
                ErrorClass::Other,
                "MitCad Cloud sent a library version that cannot be read",
            )
        })?;
    // What the versions need (mitcad#7272): the newer ones that this MitCad
    // cannot use, and the link's own, whose manifest is here.
    for entry in page["versions"].as_array_mut().into_iter().flatten() {
        if entry["version"].as_str() == Some(version) {
            entry["min_mitcad"] = json!(manifest.min_mitcad);
        }
    }
    offer(
        &mut page,
        &mut Versions {
            service,
            library,
            name: manifest.name.clone(),
            cache: None,
            read: BTreeMap::new(),
        },
    );
    if let Some(needs) = NeedsMitcad::of(&manifest.name, &manifest.min_mitcad) {
        for entry in page["versions"].as_array_mut().into_iter().flatten() {
            if entry["version"].as_str() == Some(version) {
                entry["needs_mitcad"] = needs.json();
            }
        }
    }
    let Some(found) = manifest.component(component) else {
        return Err(missing(
            "component_missing",
            "the component is not in that version of the library",
        ));
    };
    let category = manifest
        .component_groups(found)
        .first()
        .map(|group| place_text(&group.names))
        .unwrap_or_default();
    // Where the service serves a component's picture, as its cards name it.
    let preview = if found.preview.is_empty() {
        Value::Null
    } else {
        json!(format!(
            "/api/v1/libraries/{library}/components/{component}/preview"
        ))
    };
    Ok(json!({"target": {
        "kind": "library_component",
        "title": found.name,
        "author": page["publisher"]["name"].as_str().unwrap_or_default(),
        "library": {"key": library, "name": manifest.name, "versions": page["versions"]},
        "component": {
            "library": {"key": library, "name": manifest.name, "version": version,
                        "official": page["official"].as_bool().unwrap_or(false),
                        "access": access_of(&offered)},
            "key": found.id, "name": found.name, "standard": found.standard,
            "category": category, "licence": manifest.license_of(found).unwrap_or_default(),
            "tags": found.keywords, "preview_url": preview,
            "unit_system": manifest.unit_system_of(found),
            "standards_regions": found.regions(),
        },
        "version": version, "row": row, "copy": copy,
    }}))
}

fn bytes_of(response: reqwest::blocking::Response) -> Result<Vec<u8>> {
    use std::io::Read;
    if !response.status().is_success() {
        return Err(crate::http::failure(response));
    }
    let mut data = Vec::new();
    response
        .take(MAX_FILE + 1)
        .read_to_end(&mut data)
        .map_err(|e| {
            CloudError::new(ErrorClass::Network, format!("the download broke off: {e}"))
        })?;
    if data.len() as u64 > MAX_FILE {
        return Err(CloudError::new(
            ErrorClass::TooLarge,
            "a file of the library is larger than MitCad takes",
        ));
    }
    Ok(data)
}

/// One blob of a version.
pub(crate) fn blob(
    service: &Service,
    library: &str,
    version: &str,
    sha256: &str,
) -> Result<Vec<u8>> {
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CloudError::invalid("not a file of the library"));
    }
    let path = format!(
        "libraries/{}/versions/{}/blobs/{sha256}",
        library_segment(library)?,
        version_segment(version)?
    );
    let data = public(service, &path, bytes_of)?;
    if workcopy::sha256_hex(&data) != sha256.to_ascii_lowercase() {
        return Err(CloudError::new(
            ErrorClass::Other,
            "a file of the library arrived damaged",
        ));
    }
    Ok(data)
}

fn read_manifest(dir: &Path) -> Result<Manifest> {
    let data = std::fs::read(dir.join(LIBRARY_MANIFEST))
        .map_err(|e| CloudError::io("the library's manifest cannot be read", &e))?;
    read_json(&data, LIBRARY_MANIFEST).map_err(CloudError::invalid)
}

/// The files of a library folder that make its version: the manifest, the
/// index of its designs when it has one (mitcad#6102), its licence's text,
/// each component's design and previews, each connection's preview
/// (mitcad#8177).
fn library_files(dir: &Path, manifest: &Manifest) -> Vec<String> {
    let mut paths = vec![LIBRARY_MANIFEST.to_owned()];
    if dir.join(LIBRARY_INDEX).is_file() {
        paths.push(LIBRARY_INDEX.to_owned());
    }
    for licence in ["LICENSE", "LICENSE.md", "LICENSE.txt"] {
        if dir.join(licence).is_file() {
            paths.push(licence.to_owned());
        }
    }
    let mut add = |path: &str| {
        if !path.is_empty() && !paths.iter().any(|p| p == path) {
            paths.push(path.to_owned());
        }
    };
    for component in &manifest.components {
        add(&component.path);
        add(&component.preview);
        for preview in component.row_previews.values() {
            add(preview);
        }
    }
    for connection in &manifest.connections {
        add(text(connection, "preview").unwrap_or_default());
    }
    paths
}

/// What a new version of the library in `dir` changes against the last
/// approved one (`approved`: its snapshot, None for a library never
/// approved): components `added`, `removed` and `changed` (by their ids;
/// changed: their manifest entry or a file of theirs), the ready
/// `connections` of slot profiles likewise (mitcad#8177, each its `id` and
/// `name`; changed: their manifest entry or their picture), and the
/// library's `fields` that changed.
pub fn changes(dir: &Path, manifest: &Manifest, approved: Option<&Value>) -> Value {
    let named = |connection: &Value| -> Value {
        let id = text(connection, "id").unwrap_or_default();
        json!({"id": id, "name": text(connection, "name").unwrap_or(id)})
    };
    let Some(approved) = approved else {
        let added: Vec<&str> = manifest.components.iter().map(|c| c.id.as_str()).collect();
        let connections: Vec<Value> = manifest.connections.iter().map(named).collect();
        return json!({"added": added, "removed": [], "changed": [],
                      "connections": {"added": connections, "removed": [], "changed": []},
                      "fields": [], "base_version": ""});
    };
    let before: Manifest = serde_json::from_value(approved["manifest"].clone()).unwrap_or_default();
    let hashes: BTreeMap<&str, &str> = approved["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| Some((f["path"].as_str()?, f["content_sha256"].as_str()?)))
        .collect();
    let file_changed = |path: &str| -> bool {
        if path.is_empty() {
            return false;
        }
        let now = std::fs::read(dir.join(path))
            .map(|data| workcopy::sha256_hex(&data))
            .unwrap_or_default();
        hashes.get(path).copied() != Some(now.as_str())
    };
    let mut added = Vec::new();
    let mut changed = Vec::new();
    for component in &manifest.components {
        match before.component(&component.id) {
            None => added.push(component.id.clone()),
            Some(old) => {
                let files_changed = file_changed(&component.path)
                    || file_changed(&component.preview)
                    || component.row_previews.values().any(|p| file_changed(p));
                if old != component || files_changed {
                    changed.push(component.id.clone());
                }
            }
        }
    }
    let removed: Vec<&str> = before
        .components
        .iter()
        .filter(|c| manifest.component(&c.id).is_none())
        .map(|c| c.id.as_str())
        .collect();
    let connection_of = |list: &[Value], id: Option<&str>| -> Option<Value> {
        list.iter().find(|c| text(c, "id") == id).cloned()
    };
    let mut connections_added = Vec::new();
    let mut connections_changed = Vec::new();
    for connection in &manifest.connections {
        match connection_of(&before.connections, text(connection, "id")) {
            None => connections_added.push(named(connection)),
            Some(old) => {
                let picture = text(connection, "preview").unwrap_or_default();
                if old != *connection || file_changed(picture) {
                    connections_changed.push(named(connection));
                }
            }
        }
    }
    let connections_removed: Vec<Value> = before
        .connections
        .iter()
        .filter(|c| connection_of(&manifest.connections, text(c, "id")).is_none())
        .map(named)
        .collect();
    let mut fields = Vec::new();
    if before.name != manifest.name {
        fields.push("name");
    }
    if before.description != manifest.description {
        fields.push("description");
    }
    if before.license != manifest.license {
        fields.push("licence");
    }
    if before.homepage != manifest.homepage {
        fields.push("homepage");
    }
    if before.authors != manifest.authors {
        fields.push("authors");
    }
    json!({"added": added, "removed": removed, "changed": changed,
           "connections": {"added": connections_added, "removed": connections_removed,
                           "changed": connections_changed},
           "fields": fields,
           "base_version": approved["version"]["version"].as_str().unwrap_or("")})
}

/// The versions of a library's page by their names, with their states.
fn versions_sent(library: &Value) -> Vec<(String, String)> {
    library["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            Some((
                v["version"].as_str()?.to_owned(),
                v["state"].as_str().unwrap_or("approved").to_owned(),
            ))
        })
        .collect()
}

/// `library_changes`: what sending the library in `dir` now would bring
/// (against the last approved version), what the Community library still
/// needs of it (`missing`, words), and the newest version's review.
fn changes_command(service: &Service, command: &Value) -> Result<Value> {
    let dir = PathBuf::from(needed(command, "dir")?);
    let manifest = read_manifest(&dir)?;
    let mut missing = submit_problems(&manifest);
    let page = match library(service, &manifest.id) {
        Ok(page) => Some(page),
        Err(error) if error.class == ErrorClass::NotFound => None,
        Err(error) => return Err(error),
    };
    let approved = page.as_ref().map(approved_version).unwrap_or_default();
    let snapshot = if approved.is_empty() {
        None
    } else {
        Some(snapshot(service, &manifest.id, &approved)?)
    };
    let version = manifest.library_version.trim();
    if let Some(page) = &page
        && !version.is_empty()
        && versions_sent(page).iter().any(|(sent, _)| sent == version)
    {
        missing.push("This version was sent before: give the library a newer version.".to_owned());
    }
    let mut answer = changes(&dir, &manifest, snapshot.as_ref());
    answer["missing"] = json!(missing);
    answer["library"] = json!(manifest.id);
    answer["version"] = json!(version);
    answer["review"] = page.as_ref().map_or(Value::Null, newest_review);
    answer["published"] = json!(page.is_some());
    Ok(answer)
}

/// The words a refusal of a version comes with: the service's own
/// sentence for a library check, a taken id, a version sent before, a
/// project that is not public.
fn refusal(error: CloudError) -> CloudError {
    in_service_words(
        error,
        &[
            "library_check",
            "reserved_name",
            "version_exists",
            "not_public",
            "no_manifest",
            "library_taken",
        ],
    )
}

/// A refusal with one of `codes` in the service's own sentence (its short
/// `message`); any other as it is.
pub(crate) fn in_service_words(error: CloudError, codes: &[&str]) -> CloudError {
    if !error.code().is_some_and(|code| codes.contains(&code)) {
        return error;
    }
    let said = error
        .detail
        .as_ref()
        .and_then(|d| d.get("message"))
        .and_then(Value::as_str)
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|text| !text.is_empty() && text.chars().count() <= 600);
    match said {
        Some(words) => CloudError {
            message: words,
            ..error
        },
        None => error,
    }
}

/// What sending a library needs before anything is made or sent: a library
/// that lacks nothing, and an account.
fn ready_to_send(service: &Service, manifest: &Manifest) -> Result<()> {
    let missing = submit_problems(manifest);
    if let Some(first) = missing.first() {
        return Err(CloudError::invalid(first.clone()).with_detail(json!({"missing": missing})));
    }
    if !has_account(service) {
        return Err(CloudError::new(
            ErrorClass::SignedOut,
            "sending a library to the Community library needs a MitCad Cloud account",
        ));
    }
    Ok(())
}

/// `library_views`: the designs of the library in `dir` whose 3D view has to
/// be made before `library_submit` (mitcad#8141,
/// [`library_views::needed_views`]). Refused for what a submit would be.
fn views_command(service: &Service, command: &Value) -> Result<Value> {
    let dir = PathBuf::from(needed(command, "dir")?);
    let stage = PathBuf::from(needed(command, "stage")?);
    let manifest = read_manifest(&dir)?;
    ready_to_send(service, &manifest)?;
    library_views::needed_views(service, &dir, &stage, &manifest)
}

/// `library_submit`: the library in `dir` sent to the Community library as
/// a new version, in review. Its files are copied into the working copy
/// `stage` (made the first time, a public project with the library's
/// name and licence in `parent_id`, else the account's personal space),
/// uploaded, and the project's files sent with `notes`, each component's
/// table of sizes and the 3D views given (`views`) or sent before
/// ([`crate::library_views`]).
fn submit_command(service: &Service, command: &Value, control: Option<&Control>) -> Result<Value> {
    let dir = PathBuf::from(needed(command, "dir")?);
    let stage = PathBuf::from(needed(command, "stage")?);
    let notes: String = text(command, "notes")
        .unwrap_or("")
        .chars()
        .take(4000)
        .collect();
    let manifest = read_manifest(&dir)?;
    ready_to_send(service, &manifest)?;
    let views = library_views::given(command, &manifest)?;
    // The library's project: the working copy kept for it, or a new one.
    let mut copy = match WorkingCopy::find(&stage) {
        Ok(copy) if copy.root == stage && copy.state.project_id.is_some() => copy,
        _ => {
            if stage.exists() && std::fs::read_dir(&stage).is_ok_and(|mut d| d.next().is_some()) {
                return Err(CloudError::invalid(
                    "the folder for the library's project is not empty",
                ));
            }
            let name: String = manifest.name.trim().chars().take(200).collect();
            let name = name.replace('/', "-");
            let licence = manifest.license.clone();
            let parent = text(command, "parent_id").map(str::to_owned);
            let (project, space) = session::with_api(service, |api| {
                let spaces = api.spaces()?;
                let parent = match &parent {
                    Some(parent) => parent.clone(),
                    None => spaces
                        .iter()
                        .find(|space| space.kind == "personal")
                        .map(|space| space.root_id.clone())
                        .ok_or_else(|| {
                            CloudError::new(
                                ErrorClass::Forbidden,
                                "the account has no personal space for the library's project",
                            )
                        })?,
                };
                let project =
                    api.create_project_private(&parent, &name, licence.as_deref(), false)?;
                let space_id = project.space_id.clone().unwrap_or_default();
                let space = spaces.into_iter().find(|space| space.id == space_id);
                Ok((project, space))
            })?;
            let (space_name, space_kind) =
                space.as_ref().map_or((String::new(), String::new()), |s| {
                    (s.name.clone(), s.kind.clone())
                });
            workcopy::init(
                &stage,
                Origin {
                    service,
                    space_id: project.space_id.as_deref().unwrap_or_default(),
                    space_name: &space_name,
                    space_kind: &space_kind,
                    project_id: Some(&project.id),
                    project_name: &project.name,
                    role: project.access.or(Some(Role::Manager)),
                    license: project.licence.clone().or_else(|| manifest.license.clone()),
                },
            )?
        }
    };
    let project_id = copy
        .state
        .project_id
        .clone()
        .ok_or_else(|| CloudError::invalid("the library's working copy has no project"))?;
    // The library's files as they are now; the B-rep and drafting files its
    // designs refer to, when it has them.
    let paths = library_files(&dir, &manifest);
    for path in &paths {
        let data = std::fs::read(dir.join(path))
            .map_err(|e| CloudError::io(&format!("cannot read {path}"), &e))?;
        mitcad_model::file::write_atomically(&stage.join(path), &data)
            .map_err(|e| CloudError::io(&format!("cannot write {path}"), &e))?;
    }
    crate::stores::copy_stores(&dir, &stage)?;
    // Copies of the library's files, which keep their own.
    let queued = copy.save_copies(&paths)?;
    let client = mitcad_appinfo::program();
    let uploaded = session::with_api(service, |api| copy.upload(api, control, &client))?;
    if !copy.state.queue.is_empty() {
        return Err(CloudError::new(
            ErrorClass::Network,
            "the library's files could not all be uploaded; try again",
        )
        .with_detail(json!({"status": workcopy::status_json(&copy)})));
    }
    // What the service cannot read in the files (mitcad#8141).
    let space = copy.state.space_id.clone();
    let components =
        library_views::components(service, (&dir, &stage, &space), &manifest, &views, control)?;
    turns::stop_when_cancelled(control)?;
    let mut body = json!({"notes": notes});
    if !components.body.is_empty() {
        body["components"] = json!(components.body);
    }
    let library = session::with_api(service, |api| {
        api.post_json(
            &format!(
                "projects/{}/library-versions",
                crate::http::segment(&project_id)?
            ),
            &body,
        )
    })
    .map_err(refusal)?;
    Ok(json!({
        "library": library,
        "review": newest_review(&library),
        "project_id": project_id,
        "root": copy.root.to_string_lossy(),
        "queued": queued,
        "uploaded": uploaded,
        "views": components.views,
        "tables": components.tables,
    }))
}

/// `community_library_fetch`: a version of a Community library (`version`, else the
/// current one) fetched into the library cache `cache` as a commit of the
/// clone of its address; the answer names what a design pins (`url`,
/// `rev`) and the version. A version kept before is answered from the
/// cache without downloading its files again (mitcad#4070, `cached`);
/// the current one is asked of the library's page first. A Pro or
/// Enterprise version without a subscription that covers it is refused by
/// its file list, before anything is downloaded (mitcad#6093). One fetch
/// writes a library's clone at a time (mitcad#6498): a second one waits and
/// finds the version kept. Cancelled, nothing is kept. The curated placement
/// is read with a version downloaded and kept beside it (mitcad#6930,
/// `placed`); without it the version is usable all the same. The version
/// taken when none is named is the newest that this MitCad can use; one
/// named that needs a newer MitCad is refused by its manifest
/// (mitcad#7272), and so is a library that has no other.
fn fetch_command(service: &Service, command: &Value, control: Option<&Control>) -> Result<Value> {
    let library = needed(command, "library")?;
    let cache = PathBuf::from(needed(command, "cache")?);
    let asked = text(command, "version").unwrap_or("latest");
    let url = library_url(service, library);
    let mut read = BTreeMap::new();
    let wanted = if asked == "latest" {
        let mut page = self::library(service, library)?;
        let mut versions = Versions {
            service,
            library,
            name: page_name(&page, library),
            cache: Some(LibraryCache::new(&cache)),
            read: BTreeMap::new(),
        };
        let offered = offer(&mut page, &mut versions);
        read = versions.read;
        match offered.needs {
            Some(needs) => return Err(needs_newer(&needs)),
            None if offered.version.is_empty() => approved_version(&page),
            None => offered.version,
        }
    } else {
        version_segment(asked)?;
        asked.to_owned()
    };
    let _turn = turns::take(&format!("library {url} in {}", cache.display()), control)?;
    if let Some(cached) = LibraryCache::new(&cache).kept_snapshot(&url, &wanted) {
        if let Some(needs) = NeedsMitcad::of(&cached.manifest.name, &cached.manifest.min_mitcad) {
            return Err(needs_newer(&needs));
        }
        return Ok(json!({
            "library": library,
            "name": cached.manifest.name,
            "licence": cached.manifest.license.clone().unwrap_or_default(),
            "version": wanted,
            "access": LibraryRepo::open(&cached.kept.dir)
                .map(|repo| repo.access_of(&cached.kept.tag, cached.manifest.license.as_deref()))
                .ok()
                .filter(|access| !access.is_empty()),
            "url": url,
            "rev": cached.kept.rev,
            "tag": cached.kept.tag,
            "files": cached.files,
            "cached": true,
            "placed": false,
        }));
    }
    let snapshot = match read.remove(&wanted) {
        Some(read) => read,
        None => snapshot(
            service,
            library,
            if wanted.is_empty() {
                asked
            } else {
                wanted.as_str()
            },
        )?,
    };
    if let Some(needs) = NeedsMitcad::of(
        snapshot["name"].as_str().unwrap_or(library),
        &manifest_text(&snapshot["manifest"]["min_mitcad"]),
    ) {
        return Err(needs_newer(&needs));
    }
    let version = snapshot["version"]["version"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| CloudError::invalid("MitCad Cloud sent a library version without a name"))?
        .to_owned();
    let time = snapshot["version"]["created_at"]
        .as_str()
        .and_then(workcopy::rfc3339_seconds)
        .unwrap_or(0);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for file in snapshot["files"].as_array().into_iter().flatten() {
        let path = file["path"].as_str().unwrap_or_default();
        let blobs = file["blobs"].as_array().cloned().unwrap_or_default();
        let Some(content) = blobs.first().and_then(|b| b["sha256"].as_str()) else {
            continue;
        };
        turns::stop_when_cancelled(control)?;
        files.push((path.to_owned(), blob(service, library, &version, content)?));
        // The stored files a design refers to, each named as a B-rep file:
        // the service computes the version's commit with these paths, so a
        // drawing's drafting stays under them too (mitcad#6461).
        for reference in blobs.iter().skip(1) {
            let Some(sha) = reference["sha256"].as_str() else {
                continue;
            };
            turns::stop_when_cancelled(control)?;
            let data = blob(service, library, &version, sha)?;
            let name = workcopy::brep_name(&data)?;
            let brep = mitcad_model::file::brep_path(&name);
            if !files.iter().any(|(p, _)| *p == brep) {
                files.push((brep, data));
            }
        }
    }
    turns::stop_when_cancelled(control)?;
    let library_cache = LibraryCache::new(&cache);
    let kept = library_cache
        .keep_snapshot(&url, &version, time, &files)
        .map_err(|e| CloudError::new(ErrorClass::Other, e.to_string()))?;
    // Its access level beside it (mitcad#6093), told with the version from
    // then on; the version is kept and usable also when that fails.
    let access = access_of(&snapshot["version"]).to_owned();
    let _ = library_cache.keep_access(&url, &version, &access);
    let placed = placement(service, library)
        .ok()
        .and_then(|answer| keep_placement(&library_cache, service, library, &answer))
        .is_some();
    Ok(json!({
        "library": library,
        "name": snapshot["name"],
        "licence": snapshot["licence"],
        "version": version,
        "access": access,
        "url": url,
        "rev": kept.rev,
        "tag": kept.tag,
        "files": files.len(),
        "cached": false,
        "placed": placed,
    }))
}

/// The JSON commands of the Community library.
pub(crate) fn command(name: &str, command: &Value, control: Option<&Control>) -> Result<Value> {
    let service = Service::parse(needed(command, "service")?)?;
    match name {
        "community_groups" => groups(
            &service,
            text(command, "q").unwrap_or(""),
            GroupChoice::of(command),
        ),
        "library_components" => {
            let search = ComponentSearch {
                text: text(command, "q").unwrap_or("").to_owned(),
                category: text(command, "category").unwrap_or("").to_owned(),
                library: text(command, "library").unwrap_or("").to_owned(),
                subscriber: command["subscriber"].as_bool() == Some(true),
                cursor: text(command, "cursor").unwrap_or("").to_owned(),
                limit: command
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map_or(0, |limit| u32::try_from(limit).unwrap_or(MAX_LIMIT)),
            };
            components(&service, &search)
        }
        "library_info" => {
            let id = needed(command, "library")?;
            let mut page = library(&service, id)?;
            mark_fetchable(&mut page, || subscription_level(&service));
            // What the versions need, and the one that this MitCad would get
            // (mitcad#7272).
            let mut versions = Versions {
                service: &service,
                library: id,
                name: page_name(&page, id),
                cache: text(command, "cache").map(LibraryCache::new),
                read: BTreeMap::new(),
            };
            let offered = offer(&mut page, &mut versions);
            Ok(
                json!({"review": newest_review(&page), "approved": approved_version(&page),
                      "offered": offered.version,
                      "needs_mitcad": needs_json(offered.needs.as_ref()),
                      "newer_needs_mitcad": newer_json(offered.newer.as_ref()),
                      "notes": offered.notes, "library": page}),
            )
        }
        "my_libraries" => {
            if !has_account(&service) {
                return Err(CloudError::new(
                    ErrorClass::SignedOut,
                    "your libraries in MitCad Cloud need an account's sign-in",
                ));
            }
            session::with_api(&service, |api| api.get_json("account/libraries"))
        }
        "library_placement" => placement_command(&service, command),
        "library_changes" => changes_command(&service, command),
        "library_views" => views_command(&service, command),
        "library_submit" => submit_command(&service, command, control),
        "community_library_fetch" => fetch_command(&service, command, control),
        _ => Err(CloudError::invalid(format!(
            "not a MitCad Cloud command: {name}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// mitcad#6093: Enterprise opens the Pro versions too; what the page
    /// says of its current version decides those it covers, and the
    /// account's subscription is asked once, only for the others.
    #[test]
    fn each_version_says_whether_it_can_be_fetched() {
        let page = |current: &str, can_fetch: bool, versions: &[&str]| {
            let versions: Vec<Value> = versions.iter().map(|a| json!({"access": a})).collect();
            json!({"current": {"access": current}, "can_fetch": can_fetch, "versions": versions})
        };
        let marked = |mut page: Value, level: Option<&str>| -> (Vec<Value>, usize) {
            let asked = std::cell::Cell::new(0);
            mark_fetchable(&mut page, || {
                asked.set(asked.get() + 1);
                level.map(str::to_owned)
            });
            let fetch = page["versions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["can_fetch"].clone())
                .collect();
            (fetch, asked.get())
        };
        // The page's own answer is enough.
        assert_eq!(
            marked(page("pro", true, &["pro", "pro"]), None),
            (vec![json!(true), json!(true)], 0)
        );
        assert_eq!(
            marked(page("enterprise", true, &["enterprise", "pro"]), None),
            (vec![json!(true), json!(true)], 0)
        );
        assert_eq!(
            marked(page("pro", false, &["pro", "enterprise"]), None),
            (vec![json!(false), json!(false)], 0)
        );
        // A Pro subscriber at an Enterprise library with an older Pro version.
        assert_eq!(
            marked(
                page("enterprise", false, &["enterprise", "pro", "pro"]),
                Some("pro")
            ),
            (vec![json!(false), json!(true), json!(true)], 1)
        );
        // A library released as open: its closed versions stay closed.
        let released = ["everyone", "pro"];
        assert_eq!(
            marked(page("everyone", true, &released), Some("")),
            (vec![json!(true), json!(false)], 1)
        );
        assert_eq!(
            marked(page("everyone", true, &released), None),
            (vec![json!(true), Value::Null], 1)
        );
        // A service that names no levels: every version is everyone's.
        let mut old = json!({"versions": [{"version": "1.0.0"}]});
        mark_fetchable(&mut old, || None);
        assert_eq!(old["versions"][0]["can_fetch"], true);
    }

    /// mitcad#7272: a service that gives each version's `min_mitcad` is asked
    /// nothing more; the newest version this MitCad can use is offered, and
    /// neither a hidden one nor one without the subscription is.
    #[test]
    fn the_version_offered_is_the_newest_that_this_mitcad_can_use() {
        // Nothing listens there: a version without the field is unknown.
        let service = Service::parse("http://127.0.0.1:9").unwrap();
        let offered = |versions: Value| {
            let mut page = json!({"name": "Example bolts", "versions": versions});
            let mut asked = Versions {
                service: &service,
                library: "example-bolts",
                name: page_name(&page, "example-bolts"),
                cache: None,
                read: BTreeMap::new(),
            };
            let offer = offer(&mut page, &mut asked);
            (offer, page)
        };
        let version = |name: &str, oldest: &str| json!({"version": name, "state": "approved", "min_mitcad": oldest});
        let mut closed = version("4.0.0", "0.1.0");
        closed["can_fetch"] = json!(false);
        let mut hidden = version("3.5.0", "0.1.0");
        hidden["hidden"] = json!(true);
        let (offer, page) = offered(json!([
            closed,
            hidden,
            version("3.0.0", "999.0.0"),
            version("2.0.0", "998.1"),
            version("1.0.0", "0.1.0"),
            version("0.9.0", "999.0.0"),
        ]));
        assert_eq!(offer.version, "1.0.0");
        assert_eq!(offer.needs, None);
        assert_eq!(
            offer.newer.map(|needs| needs.mitcad),
            Some("999.0.0".to_owned())
        );
        let marks: Vec<&Value> = page["versions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| &v["needs_mitcad"]["mitcad"])
            .collect();
        assert_eq!(
            marks,
            [
                &Value::Null,
                &Value::Null,
                &json!("999.0.0"),
                &json!("998.1"),
                &Value::Null,
                // Older than the one offered: not looked at.
                &Value::Null
            ]
        );
        assert_eq!(
            page["versions"][2]["needs_mitcad"]["text"],
            "Example bolts needs MitCad 999.0.0 or newer."
        );

        let (offer, _) = offered(json!([version("2.0.0", "999.0.0")]));
        assert_eq!(offer.version, "");
        assert_eq!(
            offer.needs.map(|needs| needs.mitcad),
            Some("999.0.0".to_owned())
        );
        assert_eq!(offer.newer, None);

        // No version, an empty one and an unknown one stop nothing.
        for (oldest, notes) in [("soon", 1), ("", 0)] {
            let (offer, _) = offered(json!([version("2.0.0", oldest)]));
            assert_eq!(offer.version, "2.0.0", "{oldest}");
            assert_eq!(offer.notes.len(), notes, "{:?}", offer.notes);
        }
        let (offer, _) = offered(json!([{"version": "2.0.0"}]));
        assert_eq!(offer.version, "2.0.0");
    }

    #[test]
    fn ids_and_versions_stay_in_their_segments() {
        assert!(library_segment("example-bolts").is_ok());
        assert!(library_segment("../x").is_err());
        assert!(library_segment("A").is_err());
        assert_eq!(version_segment("1.2.0").unwrap(), "1.2.0");
        assert!(version_segment("1/2").is_err());
    }

    /// The service's own rules (mitcad#6182, a link's values).
    #[test]
    fn a_links_ids_and_versions_are_the_services() {
        for good in ["1", "1.2.0", "v2.0.0", "2026.11", "1.0.0-rc1", "1.0-a.b-c"] {
            assert!(is_version(good), "{good}");
        }
        for bad in [
            "",
            "v",
            "1.",
            ".1",
            "1..2",
            "1.2.3.4.5",
            "1234567890",
            "1.0.0-",
            "1.0.0--a",
            "1.0.0+b",
            "latest",
            "1_0",
        ] {
            assert!(!is_version(bad), "{bad}");
        }
        for good in ["a", "iso4762", "Hex_Bolt.2"] {
            assert!(is_component(good), "{good}");
        }
        for bad in ["", ".", "..", "-a", "a/b", "a b"] {
            assert!(!is_component(bad), "{bad}");
        }
        assert!(is_library("mitcad-parts"));
        assert!(!is_library("a"));
        assert!(!is_library("Bolts"));
    }
}
