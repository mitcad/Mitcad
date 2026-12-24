// SPDX-License-Identifier: MIT
//! Settings sync against the fake service (mitcad#1959): two computers of
//! one account on one profile and a third on another, off until turned on
//! also after a sign-in, a lost race merged, an organization's locked
//! setting, a switch made on the web, the library's files, and that no
//! computer's own or secret setting is ever in a request.
//!
//! The computers are sign-ins of their own in one process: the fake
//! answers at 127.0.0.1, which an address may also write 127.1 or 127.0.1.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::feedback::control;
use super::{Scratch, browse_to, cmd, ok, scratch};
use crate::fake::{FakeService, seeded_sync};

/// A computer: its sign-in, its stored settings and its state file.
struct Computer {
    service: String,
    name: &'static str,
    platform: &'static str,
    folder: Scratch,
    stored: Map<String, Value>,
}

impl Computer {
    fn new(fake: &FakeService, host: &str, name: &'static str) -> Self {
        let service = fake.address.replace("127.0.0.1", host);
        let started = ok(json!({"cmd": "sign_in_start", "service": service}));
        browse_to(started["url"].as_str().expect("url"));
        ok(json!({"cmd": "sign_in_wait", "service": service, "pending": started["pending"]}));
        Self {
            service,
            name,
            platform: "linux",
            folder: scratch("settings-sync"),
            stored: Map::new(),
        }
    }

    fn state(&self) -> PathBuf {
        self.folder.join("settings-sync.json")
    }

    fn set(&mut self, key: &str, value: Value) {
        self.stored.insert(key.to_owned(), value);
    }

    fn at(&self, key: &str) -> Value {
        self.stored.get(key).cloned().unwrap_or(Value::Null)
    }

    fn command(&self, name: &str, more: &Value) -> Value {
        let mut command = json!({
            "cmd": name, "service": self.service, "state": self.state().to_string_lossy(),
            "values": self.stored, "folder": self.folder.join("library").to_string_lossy(),
            "platform": self.platform, "device_name": self.name, "app_version": "1.2.3",
        });
        for (key, value) in more.as_object().into_iter().flatten() {
            command[key.as_str()] = value.clone();
        }
        command
    }

    fn ok(&self, name: &str, more: Value) -> Value {
        ok(self.command(name, &more))
    }

    /// Writes what the profile brought, as the application does; the names.
    fn take(&mut self) -> Value {
        let taken = self.ok("settings_sync_take", json!({}));
        for (key, value) in taken["apply"].as_object().expect("apply") {
            if value.is_null() {
                self.stored.remove(key);
            } else {
                self.stored.insert(key.clone(), value.clone());
            }
        }
        taken
    }

    fn start(&mut self, more: Value) -> Value {
        let answer = self.ok("settings_sync_start", more);
        self.take();
        answer
    }

    fn run(&mut self) -> Value {
        let answer = self.ok("settings_sync_run", json!({}));
        self.take();
        answer
    }

    fn profile(&self, name: &str) -> String {
        let listed = self.ok("settings_sync_profiles", json!({}));
        listed["profiles"]
            .as_array()
            .expect("profiles")
            .iter()
            .find(|p| p["name"] == name)
            .and_then(|p| p["id"].as_str())
            .unwrap_or_else(|| panic!("no profile {name}: {listed}"))
            .to_owned()
    }

    fn sign_out(&self) {
        ok(json!({"cmd": "sign_out", "service": self.service}));
    }
}

fn document(fake: &FakeService, profile: &str) -> Value {
    control(fake, "sync", &json!({}))["profiles"]
        .as_array()
        .expect("profiles")
        .iter()
        .find(|p| p["name"] == profile)
        .unwrap_or_else(|| panic!("no profile {profile}"))["document"]
        .clone()
}

fn saves(fake: &FakeService) -> usize {
    fake.world()
        .log
        .iter()
        .filter(|line| line.starts_with("POST ") && line.ends_with("/versions"))
        .count()
}

#[test]
fn a_sign_in_turns_nothing_on() {
    let fake = FakeService::start(seeded_sync());
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    one.set("appearance/theme", json!("light"));
    let state = one.ok("settings_sync_state", json!({}));
    assert_eq!(state["on"], false, "{state}");
    // A round is refused, and nothing is applied.
    let refused = cmd(one.command("settings_sync_run", &json!({"register": true})));
    assert_eq!(refused["error"]["class"], "invalid", "{refused}");
    assert_eq!(one.take()["apply"], json!({}));
    assert_eq!(one.ok("settings_sync_watch", json!({}))["watching"], false);
    let changed = one.ok("settings_sync_changed", json!({}));
    assert_eq!(changed["changed"], false);
    let asked: Vec<String> = fake
        .world()
        .log
        .iter()
        .filter(|line| line.contains("/sync/"))
        .cloned()
        .collect();
    assert!(asked.is_empty(), "the sign-in asked the service: {asked:?}");
    assert!(!one.state().exists());
    // Turned off again, the next sign-in changes nothing either.
    one.start(json!({"new_profile": "Desktop"}));
    one.ok("settings_sync_stop", json!({}));
    let before = saves(&fake);
    one.sign_out();
    let again = Computer {
        folder: scratch("settings-sync-unused"),
        ..Computer::new(&fake, "127.0.0.1", "Desktop")
    };
    drop(again);
    assert_eq!(one.ok("settings_sync_state", json!({}))["on"], false);
    assert_eq!(saves(&fake), before);
}

#[test]
fn two_computers_share_a_profile_and_a_third_stays_apart() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    one.set("appearance/theme", json!("light"));
    one.set("view/orbitSpeed", json!("2.5"));
    one.set("mainWindow/geometry", json!("PLACE-OF-THE-WINDOW"));
    one.set(
        "chat/api/codex/url",
        json!("https://SECRET-KEY@example.org"),
    );
    one.set(
        "live/brokers/1/address",
        json!("mqtt://ada:SECRET-WORD@example.org"),
    );
    one.set("textures/folders", json!(["/home/ada/FOLDER-OF-ADA"]));
    // The first computer's settings become the unused Default profile.
    let started = one.start(json!({"new_profile": "Desktop"}));
    assert_eq!(started["on"], true, "{started}");
    assert_eq!(started["profile_name"], "Desktop");
    assert_eq!(started["pushed"], 2);
    let profiles = one.ok("settings_sync_profiles", json!({}));
    assert_eq!(profiles["profiles"].as_array().map(Vec::len), Some(3));
    let saved = document(&fake, "Desktop");
    assert_eq!(
        saved["values"],
        json!({"appearance/theme": "light", "view/orbitSpeed": 2.5})
    );
    assert_eq!(saved["meta"]["appearance/theme"]["label"], "Theme");

    // The second follows it after a preview.
    let mut two = Computer::new(&fake, "127.1", "Laptop");
    two.set("appearance/theme", json!("dark"));
    two.set("view/grid", json!("false"));
    let desktop = two.profile("Desktop");
    let preview = two.ok("settings_sync_preview", json!({"profile_id": desktop}));
    let changes: Vec<String> = preview["changes"]
        .as_array()
        .expect("changes")
        .iter()
        .map(|c| format!("{} {} -> {}", c["label"], c["from"], c["to"]))
        .collect();
    assert_eq!(
        changes,
        [
            "\"Theme\" \"dark\" -> \"light\"",
            "\"Grid\" false -> null",
            "\"Orbit speed\" null -> 2.5"
        ]
    );
    // The preview changed nothing.
    assert_eq!(two.ok("settings_sync_state", json!({}))["on"], false);
    two.start(json!({"profile_id": desktop}));
    assert_eq!(two.at("appearance/theme"), "light");
    assert_eq!(two.at("view/orbitSpeed"), "2.5");
    assert_eq!(two.at("view/grid"), Value::Null);

    // The third is on a profile of its own.
    let mut three = Computer::new(&fake, "127.0.1", "Tablet");
    three.set("appearance/theme", json!("dark"));
    three.start(json!({"new_profile": "Tablet"}));

    // A change shows on the other computer of the profile, live.
    assert_eq!(two.ok("settings_sync_watch", json!({}))["watching"], true);
    let end = Instant::now() + Duration::from_secs(20);
    while two.ok("settings_sync_events", json!({}))["connected"] != true {
        assert!(Instant::now() < end, "no live events");
        std::thread::sleep(Duration::from_millis(50));
    }
    one.set("appearance/theme", json!("dark"));
    assert_eq!(one.ok("settings_sync_changed", json!({}))["changed"], true);
    assert_eq!(one.run()["pushed"], 1);
    assert_eq!(one.ok("settings_sync_changed", json!({}))["changed"], false);
    while two.ok("settings_sync_events", json!({}))["run"] != true {
        assert!(Instant::now() < end, "the change was not told");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(two.run()["incoming"], 1);
    assert_eq!(two.at("appearance/theme"), "dark");
    three.set("view/grid", json!("true"));
    three.run();
    assert_eq!(
        document(&fake, "Desktop")["values"]["view/grid"],
        Value::Null
    );
    assert_eq!(three.at("view/orbitSpeed"), Value::Null);

    // Nothing of a computer's own went out, in any profile.
    let everything = control(&fake, "sync", &json!({})).to_string();
    for own in [
        "PLACE-OF",
        "SECRET",
        "FOLDER-OF",
        "mainWindow",
        "chat/",
        "brokers",
    ] {
        assert!(!everything.contains(own), "{own} left the computer");
    }
    two.ok("settings_sync_stop", json!({}));
}

#[test]
fn a_lost_race_is_merged_by_key() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    one.set("appearance/theme", json!("light"));
    one.set("view/orbitSpeed", json!("1.5"));
    one.start(json!({"new_profile": "Desktop"}));
    // Between this computer's read and its save the laptop saves the same
    // key and another one.
    control(
        &fake,
        "sync-save",
        &json!({"profile": "Desktop", "device": "Ada's laptop", "before_next": true,
                "values": {"appearance/theme": "system", "view/grid": false}}),
    );
    one.set("appearance/theme", json!("dark"));
    let answer = one.run();
    assert_eq!(answer["pushed"], 1, "{answer}");
    assert_eq!(answer["both"], 1);
    assert_eq!(answer["incoming"], 1);
    assert_eq!(answer["merged_from"], "Ada's laptop");
    assert_eq!(answer["merged_count"], 1);
    assert_eq!(one.at("appearance/theme"), "dark");
    assert_eq!(one.at("view/grid"), "false");
    assert_eq!(
        document(&fake, "Desktop")["values"],
        json!({"appearance/theme": "dark", "view/grid": false, "view/orbitSpeed": 1.5})
    );
    // Nothing more to do.
    let quiet = one.run();
    assert_eq!(
        (&quiet["pushed"], &quiet["incoming"]),
        (&json!(0), &json!(0))
    );
}

#[test]
fn a_setting_changed_while_the_profile_was_read_stays() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    one.set("appearance/theme", json!("light"));
    one.start(json!({"new_profile": "Desktop"}));
    control(
        &fake,
        "sync-save",
        &json!({"profile": "Desktop", "values": {"appearance/theme": "dark", "view/grid": false}}),
    );
    let answer = one.ok("settings_sync_run", json!({}));
    assert_eq!(answer["incoming"], 2);
    // The user picks another theme before the application takes them.
    one.set("appearance/theme", json!("system"));
    let taken = one.take();
    assert_eq!(taken["apply"], json!({"view/grid": "false"}));
    assert_eq!(one.at("appearance/theme"), "system");
    assert_eq!(one.run()["pushed"], 1);
    assert_eq!(
        document(&fake, "Desktop")["values"]["appearance/theme"],
        "system"
    );
}

#[test]
fn an_organizations_locked_setting_cannot_be_changed_here() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    one.set("units/newDesigns", json!("in"));
    one.set("appearance/theme", json!("light"));
    one.start(json!({"new_profile": "Desktop"}));
    assert_eq!(one.at("units/newDesigns"), "in");
    // Based on the organization's: previewed, then done.
    let own = one.profile("Desktop");
    let standard = one.profile("Example standard");
    let preview = one.ok(
        "settings_sync_preview",
        json!({"profile_id": own, "base_id": standard}),
    );
    assert_eq!(preview["organization"], "Example standard");
    let locked: Vec<&Value> = preview["changes"]
        .as_array()
        .expect("changes")
        .iter()
        .filter(|c| c["locked"] == true)
        .map(|c| &c["to"])
        .collect();
    assert_eq!(locked, [&json!("mm")]);
    one.ok(
        "settings_sync_edit",
        json!({"profile_id": own, "action": "base", "base_id": standard}),
    );
    let answer = one.run();
    assert_eq!(answer["organization"], "Example standard", "{answer}");
    assert_eq!(answer["locks"], json!(["units/newDesigns"]));
    assert_eq!(answer["locked"]["units/newDesigns"], "Units of new designs");
    assert_eq!(one.at("units/newDesigns"), "mm");
    assert_eq!(one.at("sketch/fitOnEdit"), "true");
    // Changed here: put back at once, without the network.
    one.set("units/newDesigns", json!("in"));
    let calls = fake.world().log.len();
    let taken = one.take();
    assert_eq!(taken["refused"], json!(["Units of new designs"]));
    assert_eq!(one.at("units/newDesigns"), "mm");
    assert_eq!(fake.world().log.len(), calls);
    // Also when a round finds it; one's own changes go on.
    one.set("units/newDesigns", json!("in"));
    one.set("appearance/theme", json!("dark"));
    let answer = one.run();
    assert_eq!(answer["pushed"], 1, "{answer}");
    assert_eq!(answer["refused"], json!(["units/newDesigns"]));
    assert_eq!(one.at("units/newDesigns"), "mm");
    let saved = document(&fake, "Desktop");
    assert_eq!(saved["values"]["appearance/theme"], "dark");
    assert_eq!(saved["values"]["units/newDesigns"], Value::Null);
    // The lock lifted, the setting is the user's again.
    control(
        &fake,
        "sync-lock",
        &json!({"profile": "Example standard", "locked": []}),
    );
    one.run();
    one.set("units/newDesigns", json!("in"));
    assert_eq!(one.run()["pushed"], 1);
    assert_eq!(one.at("units/newDesigns"), "in");
}

#[test]
fn an_organizations_profile_is_followed_through_a_layer_of_ones_own() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    one.set("units/newDesigns", json!("in"));
    let standard = one.profile("Example standard");
    let started = one.start(json!({"profile_id": standard}));
    assert_eq!(started["layer"], true, "{started}");
    assert_eq!(one.at("units/newDesigns"), "mm");
    one.set("sketch/fitOnEdit", json!("false"));
    assert_eq!(one.run()["pushed"], 1);
    // The organization's own document is as it was.
    let profiles = control(&fake, "sync", &json!({}));
    let of = |layer: bool| {
        profiles["profiles"]
            .as_array()
            .expect("profiles")
            .iter()
            .find(|p| p["name"] == "Example standard" && p["layer"] == layer)
            .expect("the profile")["document"]["values"]
            .clone()
    };
    assert_eq!(of(false)["sketch/fitOnEdit"], true);
    assert_eq!(of(true), json!({"sketch/fitOnEdit": false}));
}

#[test]
fn a_computer_switched_on_the_web_takes_the_other_profile_and_can_go_back() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    one.set("appearance/theme", json!("light"));
    one.start(json!({"new_profile": "Desktop"}));
    control(
        &fake,
        "sync-switch",
        &json!({"device": "Desktop", "profile": "Workshop PC"}),
    );
    let answer = one.ok("settings_sync_run", json!({"followed": true}));
    one.take();
    assert_eq!(answer["profile_name"], "Workshop PC", "{answer}");
    assert_eq!(answer["before"]["name"], "Desktop");
    assert_eq!(answer["switched_changes"], 5);
    assert_eq!(one.at("appearance/theme"), "dark");
    assert_eq!(one.at("shortcuts/inspect.measure"), "M");
    // Undo.
    let back = answer["before"]["id"].clone();
    let undone = one.start(json!({"profile_id": back}));
    assert_eq!(undone["profile_name"], "Desktop");
    assert!(undone["before"].is_null());
    assert_eq!(one.at("appearance/theme"), "light");
    assert_eq!(one.at("shortcuts/inspect.measure"), Value::Null);
}

#[test]
fn a_deleted_profile_and_a_category_turned_off() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    let workshop = one.profile("Workshop PC");
    one.start(json!({"profile_id": workshop}));
    assert_eq!(one.at("view/grid"), "false");
    // View off: its settings leave the profile and stay here.
    let categories = json!(["appearance", "units", "shortcuts"]);
    one.ok(
        "settings_sync_edit",
        json!({"profile_id": workshop, "action": "categories", "categories": categories}),
    );
    one.run();
    let kept = document(&fake, "Workshop PC")["values"].clone();
    assert_eq!(kept["view/grid"], Value::Null, "{kept}");
    assert_eq!(kept["appearance/theme"], "dark");
    assert_eq!(one.at("view/grid"), "false");
    // On again: the profile has none, this computer's come back to it.
    one.ok(
        "settings_sync_edit",
        json!({"profile_id": workshop, "action": "categories",
               "categories": ["appearance", "units", "shortcuts", "view"]}),
    );
    assert_eq!(one.run()["pushed"], 2);
    // Deleted: this computer follows the Default one, which nobody saved
    // in, and gives it its settings.
    one.ok(
        "settings_sync_edit",
        json!({"profile_id": workshop, "action": "delete"}),
    );
    let answer = one.run();
    assert_eq!(answer["profile_name"], "Default", "{answer}");
    assert!(answer["before"].is_null(), "no way back to a deleted one");
    assert_eq!(one.at("appearance/theme"), "dark");
    assert_eq!(
        document(&fake, "Default")["values"]["appearance/theme"],
        "dark"
    );
}

#[test]
fn library_files_travel_with_the_profile() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    let template = one.folder.join("library/drawing-templates/a3.json");
    std::fs::create_dir_all(template.parent().expect("a folder")).expect("folder");
    std::fs::write(&template, b"{\"id\": \"a3\"}").expect("template");
    std::fs::write(one.folder.join("library/private.json"), b"{}").expect("a file");
    one.start(json!({"new_profile": "Desktop"}));
    let files = document(&fake, "Desktop")["files"].clone();
    assert_eq!(files.as_array().map(Vec::len), Some(1), "{files}");
    assert_eq!(files[0]["path"], "drawing-templates/a3.json");

    let mut two = Computer::new(&fake, "127.1", "Laptop");
    let own = two.folder.join("library/materials/mine.json");
    std::fs::create_dir_all(own.parent().expect("a folder")).expect("folder");
    std::fs::write(&own, b"{\"id\": \"mine\"}").expect("material");
    let desktop = two.profile("Desktop");
    two.start(json!({"profile_id": desktop}));
    let copy = two.folder.join("library/drawing-templates/a3.json");
    assert_eq!(
        std::fs::read(&copy).expect("the template"),
        b"{\"id\": \"a3\"}"
    );
    // The laptop's own material joined the profile and stayed there.
    assert!(own.exists());
    one.run();
    assert!(one.folder.join("library/materials/mine.json").exists());
    // Changed on one, changed on the other; removed likewise.
    std::fs::write(&copy, b"{\"id\": \"a3\", \"name\": \"A3\"}").expect("template");
    let changed = two.ok("settings_sync_changed", json!({"files": true}));
    assert_eq!(changed["changed"], true);
    two.run();
    one.run();
    assert_eq!(
        std::fs::read(&template).expect("the template"),
        b"{\"id\": \"a3\", \"name\": \"A3\"}"
    );
    std::fs::remove_file(&copy).expect("removed");
    two.run();
    one.run();
    assert!(!template.exists());
    // Their category turned off: the files leave the profile and stay here.
    let mut on: Vec<String> = crate::settings::catalogue::default_categories();
    on.retain(|id| {
        Some(id.as_str()) != crate::settings::catalogue::file_category("materials/a.json")
    });
    one.ok(
        "settings_sync_edit",
        json!({"profile_id": desktop, "action": "categories", "categories": on}),
    );
    one.run();
    assert_eq!(document(&fake, "Desktop")["files"], json!([]));
    assert!(one.folder.join("library/materials/mine.json").exists());
}

#[test]
fn offline_waits_and_says_why() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    one.set("appearance/theme", json!("light"));
    one.start(json!({"new_profile": "Desktop"}));
    one.set("appearance/theme", json!("dark"));
    fake.world().offline = true;
    let failed = cmd(one.command("settings_sync_run", &json!({})));
    assert_eq!(failed["error"]["class"], "network", "{failed}");
    let state = one.ok("settings_sync_state", json!({}));
    assert_eq!(state["problem"], "network");
    assert_eq!(state["on"], true);
    fake.world().offline = false;
    assert_eq!(one.run()["pushed"], 1);
    assert_eq!(one.ok("settings_sync_state", json!({}))["problem"], "");
    // Signed out: paused, and the settings stay.
    one.sign_out();
    let state = one.ok("settings_sync_state", json!({}));
    assert_eq!(
        (&state["on"], &state["paused"]),
        (&json!(true), &json!(true))
    );
}

/// The autosave interval of a profile on a computer that never stored one
/// (mitcad#6355): Preferences closes as OK between the round and the take,
/// which stores the interval at its default.
#[test]
fn a_default_stored_before_the_take_does_not_win_over_the_profile() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    control(
        &fake,
        "sync-save",
        &json!({"profile": "Workshop PC", "values": {"autosave/minutes": 10}}),
    );
    let workshop = one.profile("Workshop PC");
    let started = one.ok("settings_sync_start", json!({"profile_id": workshop}));
    assert_eq!(started["incoming"], 6, "{started}");
    one.set("autosave/minutes", json!("5"));
    one.set("autosave/enabled", json!("true"));
    one.set("documents/startAction", json!("start_page"));
    let saved = saves(&fake);
    one.take();
    assert_eq!(one.at("autosave/minutes"), "10");
    let quiet = one.run();
    assert_eq!(quiet["pushed"], 0, "{quiet}");
    assert_eq!(quiet["incoming"], 0);
    assert_eq!(one.ok("settings_sync_changed", json!({}))["changed"], false);
    assert_eq!(saves(&fake), saved);
    assert_eq!(
        document(&fake, "Workshop PC")["values"]["autosave/minutes"],
        10
    );

    // The same with another computer's change that waits: the stored start
    // action does not win over it, but a change the user made does.
    control(
        &fake,
        "sync-save",
        &json!({"profile": "Workshop PC",
                "values": {"documents/startAction": "new_design", "autosave/minutes": 20}}),
    );
    assert_eq!(
        one.ok("settings_sync_run", json!({}))["incoming"],
        2,
        "both wait"
    );
    one.set("autosave/minutes", json!("5"));
    one.take();
    assert_eq!(one.at("documents/startAction"), "new_design");
    assert_eq!(one.at("autosave/minutes"), "5");
    assert_eq!(one.run()["pushed"], 1);
    assert_eq!(
        document(&fake, "Workshop PC")["values"]["autosave/minutes"],
        5.0
    );
}

/// Ctrl+Tab's order without a value is settled at the application's next
/// start by how old the settings are: the profile's default is stored.
#[test]
fn a_setting_the_application_settles_itself_is_stored_at_its_default() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    one.set("documents/designSwitchOrder", json!("tabs"));
    let workshop = one.profile("Workshop PC");
    one.start(json!({"profile_id": workshop}));
    assert_eq!(one.at("documents/designSwitchOrder"), "recent");
    let quiet = one.run();
    assert_eq!(
        (&quiet["pushed"], &quiet["incoming"]),
        (&json!(0), &json!(0))
    );
}

/// Stored defaults do not cover the settings of the organization's profile
/// that are not locked, and the preview has only what changes.
#[test]
fn stored_defaults_are_no_changes_in_a_preview_or_over_an_organization() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    one.set("appearance/theme", json!("light"));
    // As OK stores them.
    for (key, value) in [
        ("autosave/enabled", "true"),
        ("autosave/minutes", "5"),
        ("sketch/fitOnEdit", "false"),
        ("units/newDesigns", "mm"),
        ("view/orbitSpeed", "1"),
        ("assembly/jointNamesFollowType", "false"),
    ] {
        one.set(key, json!(value));
    }
    one.set("assembly/jointNamesByType", json!("true"));
    let started = one.start(json!({"new_profile": "Desktop"}));
    assert_eq!(started["pushed"], 2, "{started}");
    let own = one.profile("Desktop");
    let standard = one.profile("Example standard");
    let preview = one.ok(
        "settings_sync_preview",
        json!({"profile_id": own, "base_id": standard}),
    );
    let changes = |preview: &Value| -> Vec<String> {
        preview["changes"]
            .as_array()
            .expect("changes")
            .iter()
            .map(|c| {
                format!(
                    "{} {} {}",
                    c["key"].as_str().unwrap_or(""),
                    c["from"],
                    c["to"]
                )
            })
            .collect()
    };
    assert_eq!(changes(&preview), ["sketch/fitOnEdit false true"]);
    let workshop = one.profile("Workshop PC");
    let preview = one.ok("settings_sync_preview", json!({"profile_id": workshop}));
    assert_eq!(
        changes(&preview),
        [
            "appearance/theme \"light\" \"dark\"",
            "assembly/jointNamesByType true null",
            "shortcuts/inspect.measure null \"M\"",
            "units/newDesigns \"mm\" \"in\"",
            "view/grid null false",
            "view/orbitSpeed 1.0 1.5",
        ]
    );
    // The base taken: the organization's setting comes, nothing is sent.
    one.ok(
        "settings_sync_edit",
        json!({"profile_id": own, "action": "base", "base_id": standard}),
    );
    let answer = one.run();
    assert_eq!(answer["pushed"], 0, "{answer}");
    assert_eq!(one.at("sketch/fitOnEdit"), "true");
    // Which of them are at their default, for the application.
    let at = one.ok("settings_at_default", json!({}));
    assert_eq!(
        at["keys"],
        json!([
            "assembly/jointNamesFollowType",
            "autosave/enabled",
            "autosave/minutes",
            "units/newDesigns",
            "view/orbitSpeed"
        ])
    );
}

/// Three settings Preferences and the sketch palette store at their default
/// once the user changed them and put them back (mitcad#6438).
const PUT_BACK: [(&str, &str); 3] = [
    ("view/messageBandTime", "6s"),
    ("sketch/projectBodyReferencesAsConstruction", "false"),
    ("sketch/showOpenEnds", "false"),
];

/// Settings put back to their default before this computer takes a profile
/// without them: the preview does not list them, no round sends them, and
/// the profile's later values are taken.
#[test]
fn settings_put_back_to_their_default_are_no_changes() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    for (key, value) in PUT_BACK {
        one.set(key, json!(value));
    }
    let workshop = one.profile("Workshop PC");
    let preview = one.ok("settings_sync_preview", json!({"profile_id": workshop}));
    let listed: Vec<&str> = preview["changes"]
        .as_array()
        .expect("changes")
        .iter()
        .filter_map(|change| change["key"].as_str())
        .collect();
    assert_eq!(
        listed,
        [
            "appearance/theme",
            "shortcuts/inspect.measure",
            "units/newDesigns",
            "view/grid",
            "view/orbitSpeed",
        ]
    );
    let saved = saves(&fake);
    one.start(json!({"profile_id": workshop}));
    let quiet = one.run();
    assert_eq!(quiet["pushed"], 0, "{quiet}");
    assert_eq!(saves(&fake), saved);
    for (key, _) in PUT_BACK {
        assert!(document(&fake, "Workshop PC")["values"].get(key).is_none());
    }
    control(
        &fake,
        "sync-save",
        &json!({"profile": "Workshop PC", "values": {
            "view/messageBandTime": "15s", "sketch/showOpenEnds": true,
            "sketch/projectBodyReferencesAsConstruction": true}}),
    );
    let answer = one.run();
    assert_eq!(answer["pushed"], 0, "{answer}");
    assert_eq!(answer["incoming"], 3, "{answer}");
    assert_eq!(one.at("view/messageBandTime"), "15s");
    assert_eq!(one.at("sketch/showOpenEnds"), "true");
    assert_eq!(one.at("sketch/projectBodyReferencesAsConstruction"), "true");
}

/// The same stored after a round without them: another computer's value
/// wins over the default, and what the user changed here still wins and is
/// sent (mitcad#6438).
#[test]
fn a_default_stored_since_the_last_round_does_not_win_but_a_change_does() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    let workshop = one.profile("Workshop PC");
    one.start(json!({"profile_id": workshop}));
    for (key, value) in PUT_BACK {
        one.set(key, json!(value));
    }
    one.set("sketch/showOpenEnds", json!("true"));
    control(
        &fake,
        "sync-save",
        &json!({"profile": "Workshop PC", "values": {
            "view/messageBandTime": "15s",
            "sketch/projectBodyReferencesAsConstruction": true}}),
    );
    let answer = one.run();
    assert_eq!(answer["pushed"], 1, "{answer}");
    assert_eq!(answer["incoming"], 2, "{answer}");
    assert_eq!(answer["both"], 0, "{answer}");
    assert_eq!(one.at("view/messageBandTime"), "15s");
    assert_eq!(one.at("sketch/projectBodyReferencesAsConstruction"), "true");
    assert_eq!(
        document(&fake, "Workshop PC")["values"]["sketch/showOpenEnds"],
        true
    );

    // Changed on both sides: this computer's change wins, also over the
    // default, and so does its way back to the default.
    one.set("view/messageBandTime", json!("until-closed"));
    control(
        &fake,
        "sync-save",
        &json!({"profile": "Workshop PC", "values": {"view/messageBandTime": "6s"}}),
    );
    let answer = one.run();
    assert_eq!(answer["pushed"], 1, "{answer}");
    assert_eq!(answer["both"], 1, "{answer}");
    let stored = |fake: &FakeService| {
        document(fake, "Workshop PC")["values"]["view/messageBandTime"].clone()
    };
    assert_eq!(stored(&fake), "until-closed");
    one.set("view/messageBandTime", json!("6s"));
    assert_eq!(one.run()["pushed"], 1);
    assert_eq!(stored(&fake), "6s");
}

/// "2 changes merged from Desktop" on Desktop itself (mitcad#6355): what
/// came was the organization's.
#[test]
fn this_computer_is_never_the_one_changes_were_merged_from() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    one.set("units/newDesigns", json!("in"));
    one.start(json!({"new_profile": "Desktop"}));
    one.set("appearance/theme", json!("dark"));
    one.run();
    let own = one.profile("Desktop");
    let standard = one.profile("Example standard");
    one.ok(
        "settings_sync_edit",
        json!({"profile_id": own, "action": "base", "base_id": standard}),
    );
    one.set("view/orbitSpeed", json!("2"));
    let answer = one.run();
    assert_eq!(answer["pushed"], 1, "{answer}");
    assert_eq!(answer["incoming"], 2);
    assert_eq!(
        (&answer["merged_from"], &answer["merged_count"]),
        (&json!(""), &json!(0))
    );
    // Another computer's version seen in an earlier round is not named for
    // later changes of the organization's either.
    control(
        &fake,
        "sync-save",
        &json!({"profile": "Desktop", "device": "Laptop", "values": {"view/grid": false}}),
    );
    assert_eq!(one.run()["incoming"], 1);
    control(
        &fake,
        "sync-save",
        &json!({"profile": "Example standard", "values": {"autosave/minutes": 10}}),
    );
    one.set("view/orbitSpeed", json!("3"));
    let answer = one.run();
    assert_eq!(answer["incoming"], 1, "{answer}");
    assert_eq!(answer["merged_count"], 0);
    // Another computer's change together with one made here names it.
    control(
        &fake,
        "sync-save",
        &json!({"profile": "Desktop", "device": "Laptop", "values": {"view/grid": null}}),
    );
    one.set("view/orbitSpeed", json!("2"));
    let answer = one.run();
    assert_eq!(answer["merged_from"], "Laptop", "{answer}");
    assert_eq!(answer["merged_count"], 1);
}

/// The 3D mouse's own switch, which Preferences stores beside the mouse's
/// other settings (mitcad#6362).
#[test]
fn the_3d_mouse_switched_off_is_off_on_the_other_computer() {
    let fake = FakeService::start(seeded_sync());
    fake.world().sync.forget_scenario();
    let mut one = Computer::new(&fake, "127.0.0.1", "Desktop");
    one.set("view/spaceMouse", json!("true"));
    one.set("view/spaceMouseSpeed", json!("2"));
    one.start(json!({"new_profile": "Desktop"}));
    let mut two = Computer::new(&fake, "127.1", "Laptop");
    two.set("view/spaceMouse", json!("true"));
    let desktop = two.profile("Desktop");
    two.start(json!({"profile_id": desktop}));
    assert_eq!(two.at("view/spaceMouseSpeed"), "2");

    one.set("view/spaceMouse", json!("false"));
    assert_eq!(one.run()["pushed"], 1);
    assert_eq!(
        document(&fake, "Desktop")["values"]["view/spaceMouse"],
        false
    );
    // The preview names it as Preferences does.
    let preview = two.ok("settings_sync_preview", json!({"profile_id": desktop}));
    assert_eq!(preview["changes"].as_array().map(Vec::len), Some(1));
    let row = &preview["changes"][0];
    assert_eq!(row["label"], "Use a 3D mouse", "{preview}");
    assert_eq!(row["to"], false);
    assert_eq!(two.run()["incoming"], 1);
    assert_eq!(two.at("view/spaceMouse"), "false");
    assert_eq!(two.at("view/spaceMouseSpeed"), "2");

    // Switched on again there, it is on here too.
    two.set("view/spaceMouse", json!("true"));
    assert_eq!(two.run()["pushed"], 1);
    assert_eq!(one.run()["incoming"], 1);
    assert_ne!(one.at("view/spaceMouse"), "false");
}
