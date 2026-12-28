// SPDX-License-Identifier: MIT
//! Every settings key of the application has a class (mitcad#1959): the
//! sources in `app/` are read for keys, and one without a row in
//! `settings/catalogue.rs` fails here. A new setting gets its row there:
//! synced with its category, this computer's own, or a secret.
//!
//! What counts as a key: a string literal `group/name` in a source that
//! uses `QSettings`, or anywhere when its group is one of the catalogue's;
//! the value of a constant named after a key, group or setting; and a
//! group constant with a name added to it.
//!
//! A synced setting also has its default in `settings/defaults.tsv`, or a
//! place in `NO_DEFAULT` with the reason why it has none (mitcad#6438).
//!
//! Every synced setting also goes with Preferences › Export Settings, or
//! has a reason here not to (mitcad#6470).
//!
//! `tools/light-checks/settings-catalogue.py` finds such a key before a
//! build by the same reading, with the rows and `NOT_SETTINGS` read from
//! here: a change of the reading goes into both.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::settings::catalogue::{
    self, CATEGORIES, Class, RULES, defaults, file_category, rule, synced_rule,
};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Literals that look like a key and are none: units, menu paths, protocol
/// methods, media types, file types.
const NOT_SETTINGS: &[&str] = &[
    "MitCadSettings/",
    "feed/min",
    "image/png",
    "in/min",
    "in/rev",
    "key/diameter",
    "key/side",
    "m/s",
    "menu",
    "menu/",
    "mitcad-settings",
    "mitcad/",
    "mitcadShowsPlace",
    "mm/min",
    "mm/rev",
    "move/copy",
    "my_library", // a group of an exported settings file, not a key
    "notifications/",
    "plunge/min",
    "resources/read",
    "run-",
    "sketch/editor", // an outline's roles, not stored
    "sketch/tool",
    "tools/call",
];

fn sources(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("app/").flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "tests") {
                sources(&path, out);
            }
        } else if path
            .extension()
            .is_some_and(|e| e == "cpp" || e == "hpp" || e == "mm")
        {
            out.push(path);
        }
    }
}

/// The string literals of a line, each with what stands before it.
fn literals(line: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(open) = line[at..].find('"').map(|i| at + i) {
        let mut end = open + 1;
        let bytes = line.as_bytes();
        while end < bytes.len() && bytes[end] != b'"' {
            end += if bytes[end] == b'\\' { 2 } else { 1 };
        }
        if end >= bytes.len() {
            break;
        }
        out.push((&line[..open], &line[open + 1..end]));
        at = end + 1;
    }
    out
}

/// `group/name`, perhaps deeper, perhaps a prefix ending in `/`.
fn looks_like_a_key(text: &str) -> bool {
    let mut parts = text.trim_end_matches('/').split('/');
    let group = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();
    group.starts_with(|c: char| c.is_ascii_lowercase())
        && group.bytes().all(|b| b.is_ascii_alphanumeric())
        && !rest.is_empty()
        && rest.iter().all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'%')
        })
}

/// The name of the constant a literal is the value of (`kOpenKey` of
/// `const QString kOpenKey = QStringLiteral(`).
fn constant(before: &str) -> Option<&str> {
    let before = before
        .trim_end()
        .trim_end_matches("QStringLiteral(")
        .trim_end_matches("QLatin1String(")
        .trim_end()
        .strip_suffix('=')?
        .trim_end()
        .trim_end_matches("[]");
    let name = before.rsplit([' ', '*']).next()?;
    (name.starts_with('k') && name[1..].starts_with(|c: char| c.is_ascii_uppercase()))
        .then_some(name)
}

fn is_classified(key: &str) -> bool {
    // A name filled in ("chat/api/%1/url") is judged by what is fixed.
    let fixed = key.split('%').next().unwrap_or(key);
    if fixed.ends_with('/') {
        let bare = fixed.trim_end_matches('/');
        return rule(&format!("{fixed}x")).is_some()
            || RULES.iter().any(|rule| rule.key.starts_with(fixed))
            || rule(bare).is_some();
    }
    // The key a group's row is named after ("view/spaceMouse" of
    // "view/spaceMouse*") is not in the group (mitcad#6362).
    let names_a_group = fixed == key
        && key.ends_with(|c: char| c.is_ascii_alphanumeric())
        && RULES.iter().any(|r| r.key.strip_suffix('*') == Some(key));
    rule(fixed).is_some() || !names_a_group && rule(&format!("{fixed}/x")).is_some()
}

#[test]
fn every_settings_key_of_the_application_has_a_class() {
    let groups: BTreeSet<&str> = RULES
        .iter()
        .filter_map(|rule| rule.key.split_once('/').map(|(group, _)| group))
        .collect();
    let mut files = Vec::new();
    sources(&repository().join("app"), &mut files);
    assert!(
        files.len() > 500,
        "the application's sources were not found"
    );
    let mut keys: BTreeMap<String, String> = BTreeMap::new();
    for file in &files {
        let text = std::fs::read_to_string(file).expect("a source");
        let uses_settings = text.contains("QSettings");
        let mut prefixes: BTreeMap<&str, &str> = BTreeMap::new();
        let mut found: BTreeSet<String> = BTreeSet::new();
        for line in text.lines() {
            let line = line.trim_start();
            if line.starts_with("//") || line.starts_with('#') {
                continue;
            }
            for (before, literal) in literals(line) {
                let group = literal.split('/').next().unwrap_or("");
                if looks_like_a_key(literal) && (uses_settings || groups.contains(group)) {
                    found.insert(literal.to_owned());
                }
                if !uses_settings {
                    continue;
                }
                if let Some(name) = constant(before) {
                    if let Some(prefix) = literal.strip_suffix('/')
                        && prefix.bytes().all(|b| b.is_ascii_alphanumeric())
                    {
                        prefixes.insert(name, literal);
                    } else if ["Key", "Group", "Setting", "Array"]
                        .iter()
                        .any(|part| name.contains(part))
                        && literal.starts_with(|c: char| c.is_ascii_alphabetic())
                        && literal
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_-/.".contains(&b))
                    {
                        found.insert(literal.to_owned());
                    }
                }
                // kGroup + QStringLiteral("name")
                let added = before
                    .trim_end_matches("QStringLiteral(")
                    .trim_end_matches("QLatin1String(")
                    .trim_end();
                if let Some(added) = added.strip_suffix('+')
                    && let Some(name) = added
                        .trim_end()
                        .rsplit(|c: char| !c.is_ascii_alphanumeric())
                        .next()
                    && let Some(prefix) = prefixes.get(name)
                {
                    found.insert(format!("{prefix}{literal}"));
                }
            }
        }
        for key in found {
            keys.entry(key)
                .or_insert_with(|| file.display().to_string());
        }
    }
    assert!(keys.len() > 300, "only {} keys were found", keys.len());
    let missing: Vec<String> = keys
        .iter()
        .filter(|(key, _)| {
            !NOT_SETTINGS
                .iter()
                .any(|not| key == not || not.ends_with('/') && key.starts_with(not))
        })
        .filter(|(key, _)| !is_classified(key))
        .map(|(key, file)| format!("{key} ({file})"))
        .collect();
    assert!(
        missing.is_empty(),
        "settings keys without a class; add a row for each to core/cloud/src/settings/catalogue.rs \
         (synced, device or secret), or to NOT_SETTINGS here when it is no setting:\n{}",
        missing.join("\n")
    );
}

#[test]
fn the_catalogues_rows_are_sound() {
    let mut seen = BTreeSet::new();
    for rule in RULES {
        assert!(seen.insert(rule.key), "{} stands twice", rule.key);
        if rule.class == Class::Synced {
            assert!(
                CATEGORIES.iter().any(|c| c.id == rule.category),
                "{} has no category",
                rule.key
            );
            assert!(!rule.label.is_empty(), "{} has no name", rule.key);
            // Reached: no earlier row takes it.
            let key = format!("{}x", rule.key.trim_end_matches('*'));
            let key = if rule.is_prefix() {
                key.as_str()
            } else {
                rule.key
            };
            assert_eq!(catalogue::rule(key), Some(rule), "{key} is never reached");
        } else {
            assert!(rule.category.is_empty() && rule.label.is_empty());
        }
    }
}

/// The names stand in the application's list too, where the translations
/// are taken from.
#[test]
fn every_name_can_be_translated() {
    let list = repository().join("app/cloud/SettingNames.cpp");
    let text = std::fs::read_to_string(&list).expect("app/cloud/SettingNames.cpp");
    let names = RULES
        .iter()
        .filter(|rule| rule.class == Class::Synced)
        .map(|rule| rule.label)
        .chain(CATEGORIES.iter().map(|c| c.name));
    let missing: BTreeSet<&str> = names
        .filter(|name| !text.contains(&format!("QT_TRANSLATE_NOOP(\"SettingNames\", \"{name}\")")))
        .collect();
    assert!(
        missing.is_empty(),
        "add these names to app/cloud/SettingNames.cpp: {missing:#?}"
    );
}

/// Each synced setting is in the application's table of locked controls,
/// with its control in Preferences or as one without, and the controls
/// named there exist: an organization's locked setting shows as locked on
/// its own page.
#[test]
fn every_synced_setting_shows_its_lock() {
    let app = repository().join("app");
    let table = std::fs::read_to_string(app.join("cloud/SettingLocks.cpp"))
        .expect("the table")
        .replace("\r\n", "\n");
    let missing: Vec<&str> = RULES
        .iter()
        .filter(|rule| rule.class == Class::Synced)
        .map(|rule| rule.key)
        .filter(|key| {
            !table.contains(&format!("    {{\"{key}\", \""))
                && !table.contains(&format!("    \"{key}\",\n"))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "add these settings to app/cloud/SettingLocks.cpp, with their control in Preferences or \
         to kElsewhere: {missing:#?}"
    );
    let mut files = Vec::new();
    sources(&app, &mut files);
    let text: String = files
        .iter()
        .filter(|file| !file.ends_with("cloud/SettingLocks.cpp"))
        .map(|file| std::fs::read_to_string(file).expect("a source"))
        .collect();
    let gone: Vec<&str> = table
        .lines()
        .filter_map(|line| line.trim().strip_prefix("{\"")?.strip_suffix("\"},"))
        .filter_map(|row| row.split_once("\", \""))
        .map(|(_, control)| control)
        .filter(|control| match control.strip_suffix('*') {
            Some(start) => !text.contains(&format!("\"{start}")),
            None => !text.contains(&format!("\"{control}\"")),
        })
        .collect();
    assert!(gone.is_empty(), "no control has these names: {gone:#?}");
}

/// Synced settings that Preferences › Export Settings leaves out, each with
/// its reason.
const NOT_EXPORTED: &[(&str, &str)] = &[
    ("sketch/curvatureComb", "no longer read"),
    ("sketch/showPoints", "no longer read"),
    ("sketch3d/curvatureComb", "no longer read"),
    ("start/showAtLaunch", "no longer read"),
];

/// The keys and prefixes a settings file carries: the application's rows
/// `{"<key>", "<group>", PathKind::…}`.
fn exported_rows(source: &str) -> Vec<&str> {
    source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .filter_map(|line| line.split_once("{\"")?.1.split_once("\", \""))
        .filter(|(_, rest)| {
            rest.split_once("\", ")
                .is_some_and(|(_, kind)| kind.starts_with("PathKind::"))
        })
        .map(|(key, _)| key)
        .collect()
}

/// A setting that follows its user through settings sync also goes with
/// Export Settings: it has a row in the application's table, or a reason
/// above (mitcad#6470).
#[test]
fn every_synced_setting_is_exported() {
    let table = repository().join("app/framework/SettingsTransfer.cpp");
    let table = std::fs::read_to_string(&table).expect("app/framework/SettingsTransfer.cpp");
    let rows = exported_rows(&table);
    assert!(rows.len() > 200, "only {} rows were found", rows.len());
    let exported = |key: &str| {
        let key = key.trim_end_matches('*');
        rows.iter()
            .any(|row| key == *row || row.ends_with(['/', '.']) && key.starts_with(*row))
    };
    let missing: Vec<&str> = RULES
        .iter()
        .filter(|rule| rule.class == Class::Synced)
        .map(|rule| rule.key)
        .filter(|key| !exported(key) && !NOT_EXPORTED.iter().any(|(not, _)| not == key))
        .collect();
    assert!(
        missing.is_empty(),
        "Export Settings leaves these settings out; add a row for each to kRules and to \
         kKeptWhenAbsent in app/framework/SettingsTransfer.cpp, or a reason to NOT_EXPORTED \
         here: {missing:#?}"
    );
    for (key, reason) in NOT_EXPORTED {
        assert!(!reason.is_empty(), "{key} has no reason");
        assert!(synced_rule(key).is_some(), "{key} is not synced");
        assert!(!exported(key), "{key} is exported");
    }
}

#[test]
fn nothing_of_the_computers_own_or_secret_is_synced() {
    for key in [
        "mainWindow/geometry",
        "mainWindow/screen",
        "dockState/state",
        "floating/timelineWindow/geometry",
        "recentFiles",
        "start/recentOpened",
        "start/pinnedDesigns",
        "textures/folders",
        "fonts/folders",
        "mcp/folders",
        "import/iamSearchFolders",
        "import/boardModelFolders",
        "remote/git",
        "print/slicerProgram",
        "cache/diskMegabytes",
        "render/device",
        "render/worker",
        "Installation/Scope",
        "updates/lastCheck",
        "recentCommandCounts/sketch.line",
        "shortcutSets/state",
        "chat/api/codex/url",
        "chat/always/codex",
        "chat/agent",
        "ai/agentsMayResolveComments",
        "remote/defaultBroker",
        "live/brokers/1/address",
        "cloud/enabled",
        "cloud/service",
        "versions/email",
        "a/setting/nobody/classified",
    ] {
        assert!(synced_rule(key).is_none(), "{key} would be synced");
    }
}

#[test]
fn only_the_librarys_own_folders_are_synced() {
    assert_eq!(
        file_category("drawing-templates/a3.json"),
        Some("templates")
    );
    assert_eq!(
        file_category("materials/vendor/pla.json"),
        Some("materials")
    );
    assert_eq!(file_category("print/printers/one.json"), Some("materials"));
    for path in [
        "drawing-templates/",
        "drawing-templates/a3.exe",
        "secrets/key.json",
        "settings.json",
    ] {
        assert_eq!(file_category(path), None, "{path}");
    }
}

/// The synced single settings without a row in `settings/defaults.tsv`, each
/// with the reason: nothing the application stores for it stands for its
/// default. A setting whose default the application does store, also only
/// once the user changed it and put it back, belongs in the table instead.
const NO_DEFAULT: &[(&str, &str)] = &[
    ("interface/language", "no key: the system's language"),
    ("appearance/fontFamily", "no key: the system's font"),
    ("view/selectedFaceColor", "no key: follows Selection color"),
    (
        "view/navigationPreset",
        "no key: a scheme chosen by its name",
    ),
    (
        "view/navigation",
        "an earlier version's; view/navigationScheme replaces it",
    ),
    (
        "view/navigationBindings",
        "no key until Custom is chosen: follows the scheme",
    ),
    ("view/planeColor", "no key: the theme's color"),
    (
        "designPolicy/ownPresets",
        "the user's list; no key when empty",
    ),
    (
        "panels/defaultDistance",
        "no key: each command's own distance",
    ),
    ("suppliers/region", "no key: the system's region"),
    ("suppliers/shops", "the user's list; no key when empty"),
    (
        "commandLayout/user",
        "the user's changes; no key without any",
    ),
    (
        "quickAccess/commands",
        "an earlier version's list, taken over into quickAccess/items",
    ),
    ("recentCommandPins", "the user's list; no key when empty"),
    ("recentCommandOrder", "no key: the newest first"),
    ("sketch/profileFillColor", "no key: the theme's color"),
    ("sketch/constructionColor", "no key: the theme's color"),
    (
        "sketch/valueFieldCharacters",
        "no key: the width the fields' texts need",
    ),
    ("sketch/showPoints", "no longer read"),
    ("sketch/curvatureComb", "no longer read"),
    ("sketch3d/curvatureComb", "no longer read"),
    (
        "libraries/sources",
        "the user's list, compared by its shared addresses",
    ),
    ("floating/leftSplit", "no key: follows the cards' contents"),
    ("commandPanel/dockWidth", "follows the text's size"),
    ("browser/cardWidth", "follows the card's contents"),
    ("inspector/cardWidth", "follows the card's contents"),
    ("projects/cardWidth", "follows the card's contents"),
    ("projects/dockWidth", "follows the panel's contents"),
];

/// The synced single settings (not a group's row) that are neither among
/// `rows`, the keys with a default for every platform, nor in
/// [`NO_DEFAULT`].
fn without_a_default(rows: &BTreeSet<&str>) -> Vec<&'static str> {
    RULES
        .iter()
        .filter(|rule| rule.class == Class::Synced && !rule.is_prefix())
        .map(|rule| rule.key)
        .filter(|key| !rows.contains(key) && !NO_DEFAULT.iter().any(|(none, _)| none == key))
        .collect()
}

/// A synced setting without its default would be sent and listed in the
/// preview as a change once it is stored at it (mitcad#6438).
#[test]
fn every_synced_setting_has_its_default_or_a_reason_for_none() {
    let rows: BTreeSet<&str> = defaults()
        .filter(|(_, _, platform)| platform.is_empty())
        .map(|(key, _, _)| key)
        .collect();
    let missing = without_a_default(&rows);
    assert!(
        missing.is_empty(),
        "settings without a default; add a row for each to core/cloud/src/settings/defaults.tsv \
         with what the application stores for its default, or to NO_DEFAULT here with the reason \
         when it has none of its own:\n{}",
        missing.join("\n")
    );
    let mut seen = BTreeSet::new();
    for (key, reason) in NO_DEFAULT {
        assert!(seen.insert(key), "{key} stands twice in NO_DEFAULT");
        assert!(!reason.is_empty(), "{key} has no reason");
        assert!(
            RULES
                .iter()
                .any(|rule| rule.key == *key && rule.class == Class::Synced && !rule.is_prefix()),
            "{key} of NO_DEFAULT is no synced single setting"
        );
        assert!(
            !defaults().any(|(row, _, _)| row == *key),
            "{key} has a row in defaults.tsv and stands in NO_DEFAULT"
        );
    }
    // Taking a row away is found.
    for key in [
        "view/messageBandTime",
        "sketch/projectBodyReferencesAsConstruction",
        "sketch/showOpenEnds",
    ] {
        let mut fewer = rows.clone();
        assert!(fewer.remove(key), "{key} has no row");
        assert_eq!(without_a_default(&fewer), [key]);
    }
}
