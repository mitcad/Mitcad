// SPDX-License-Identifier: MIT
//! The standards and suppliers of a library's configuration rows
//! (mitcad#949): a manifest with `suppliers` and the components' `rows`
//! (`standards`, `supplier_parts`) read and checked (`library check`
//! refuses an article of an unknown supplier and a date that is none),
//! answered by `library_show`, `library_configure` and `library_search`; a
//! manifest of today without them reads as before; and a fetched library
//! whose repository an enabled source has, or whose id a fetched library
//! replaces, is not listed beside it. Nothing goes over the network; the
//! parts that fetch are skipped without git.
//!
//! The suppliers' shops (mitcad#950): `supplier_shops` lists MitCad's
//! suppliers with their shops by region, `supplier_links` gives articles
//! and parts list rows their product links in a region, and `library
//! check` refuses an article's region that is no region code.

use serde_json::{Value, json};

use super::remote::{slashes, system_git, tip};
use super::*;
use crate::library::manifest::{Manifest, valid_date};
use crate::library::{LibraryCache, api};
use crate::remote::GitCli;

fn library_command(cache: &LibraryCache, git: Option<&GitCli>, command: Value) -> Value {
    serde_json::from_str(&api::command(&command.to_string(), cache, git, None).unwrap()).unwrap()
}

/// A socket head screw of three rows: M6x6 (no standard), M6x8 (DIN 912
/// only) and M6x10 (both standards).
fn screw() -> String {
    let mut doc = Document::new(MockKernel::default());
    for command in [
        json!({"cmd": "add_parameter", "name": "d", "expression": "6 mm"}),
        json!({"cmd": "add_parameter", "name": "L", "expression": "10 mm"}),
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": "d", "height": "d"}),
        json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
            "extent": {"type": "distance", "distance": "L"}, "operation": "new_body"}}),
        json!({"cmd": "set_configurations", "configurations": {
        "selectors": ["Size", "Length"], "parameters": ["d", "L"], "default": "M6x10",
        "rows": [
            {"name": "M6x6", "select": {"Size": "M6", "Length": "6"}, "values": {"d": "6 mm", "L": "6 mm"}},
            {"name": "M6x8", "select": {"Size": "M6", "Length": "8"}, "values": {"d": "6 mm", "L": "8 mm"}},
            {"name": "M6x10", "select": {"Size": "M6", "Length": "10"}, "values": {"d": "6 mm", "L": "10 mm"}}
        ]}}),
    ] {
        doc.command(&command.to_string()).unwrap();
    }
    doc.to_json()
}

fn article(supplier: &str, number: &str) -> Value {
    json!({"supplier": supplier, "part_number": number, "material": "8.8", "finish": "zinc-plated",
           "checked": "2026-10-30"})
}

/// The manifest of a library with the screw: its rows tagged, two
/// suppliers.
fn tagged_manifest(id: &str) -> Value {
    json!({"format": "mitcad-library", "version": 1, "id": id, "name": "Test screws",
    "license": "MIT",
    "suppliers": [{"id": "acme", "name": "Acme", "url": "https://acme.example.org"},
                  {"id": "bolts-r-us", "name": "Bolts R Us"}],
    "categories": [{"id": "screws", "name": "General fasteners/Screws"}],
    "components": [
        {"id": "iso4762", "path": "screws/iso4762.mitcad", "name": "Hexagon socket head cap screw",
         "category": "screws", "standard": "ISO 4762 / DIN 912",
         "designation": "{standard} {Size}x{Length}",
         "rows": {
             "M6x6": {"standards": ["non-standard"], "supplier_parts": [article("acme", "A 6 6")]},
             "M6x8": {"standards": ["DIN 912"], "supplier_parts": [article("acme", "A 6 8")]},
             "M6x10": {"standards": ["ISO 4762", "DIN 912"],
                       "supplier_parts": [article("acme", "A 6 10"), article("bolts-r-us", "BRU-610")]}
         }}
    ]})
}

/// A library folder with the screw and `manifest`, recorded with git and
/// tagged `v1.0.0` when `record`.
fn write_library(dir: &Path, manifest: &Value, record: bool) {
    fs::create_dir_all(dir.join("screws")).unwrap();
    fs::write(dir.join("mitcad-library.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("LICENSE"), "MIT\n").unwrap();
    fs::write(dir.join("screws/iso4762.mitcad"), screw()).unwrap();
    if record {
        git(dir, &["init", "-q"]).unwrap();
        git(dir, &["add", "-A"]).unwrap();
        git(dir, &["commit", "-q", "-m", "Screws"]).unwrap();
        git(dir, &["tag", "v1.0.0"]).unwrap();
    }
}

#[test]
fn rows_standards_and_suppliers_are_read_and_checked() {
    let manifest: Manifest = serde_json::from_value(tagged_manifest("test-screws")).unwrap();
    let problems = manifest.problems();
    assert_eq!(problems.errors, Vec::<String>::new());
    let screw = manifest.component("iso4762").unwrap();
    assert_eq!(screw.rows.len(), 3);
    assert_eq!(
        screw.rows["M6x10"].standards,
        vec!["ISO 4762".to_owned(), "DIN 912".to_owned()]
    );
    // The standards in the component's order (ISO before DIN), whatever
    // the rows' order; non-standard last.
    let order = ["M6x6", "M6x8", "M6x10"].map(str::to_owned);
    assert_eq!(
        screw.row_standards(&order),
        vec!["ISO 4762", "DIN 912", "non-standard"]
    );
    let suppliers: Vec<&str> = screw
        .row_suppliers(&manifest.suppliers)
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(suppliers, ["acme", "bolts-r-us"]);
    // The articles with their suppliers' names.
    let parts = manifest.named_supplier_parts(screw, "M6x10");
    assert_eq!(parts[1].supplier_name, "Bolts R Us");
    assert_eq!(parts[0].text(), "Acme A 6 10 (8.8 zinc-plated)");
    // Written back as read.
    let again: Manifest = serde_json::from_value(serde_json::to_value(&manifest).unwrap()).unwrap();
    assert_eq!(again, manifest);

    // An article of a supplier the library does not list, a date that is
    // none, an empty part number: errors.
    let mut broken = tagged_manifest("test-screws");
    broken["components"][0]["rows"]["M6x8"]["supplier_parts"] = json!([
        {"supplier": "nobody", "part_number": "N 1", "checked": "2026-10-30"},
        {"supplier": "acme", "part_number": " ", "checked": "30.10.2026"}
    ]);
    broken["suppliers"][1]["url"] = json!("http://bolts.example.org");
    let manifest: Manifest = serde_json::from_value(broken).unwrap();
    let errors = manifest.problems().errors.join("\n");
    assert!(
        errors.contains(
            "iso4762: the row M6x8's supplier_parts[0]: the supplier nobody is not one of the \
             library's suppliers"
        ),
        "{errors}"
    );
    assert!(
        errors.contains("supplier_parts[1]: checked 30.10.2026 is no date (YYYY-MM-DD)"),
        "{errors}"
    );
    assert!(
        errors.contains("supplier_parts[1]: no part number"),
        "{errors}"
    );
    assert!(
        errors.contains("suppliers[1]: the url http://bolts.example.org is no https:// address"),
        "{errors}"
    );
    assert!(valid_date("2026-10-30") && !valid_date("2026-13-01") && !valid_date("26-10-30"));

    // A manifest of today: no rows, no suppliers, the same problems as
    // before; unknown fields are still ignored.
    let today: Manifest = serde_json::from_value(json!({
        "format": "mitcad-library", "version": 1, "id": "test-old", "name": "Old", "license": "MIT",
        "components": [{"id": "pin", "path": "pins/pin.mitcad", "name": "Pin", "standard": "TP 1",
                        "future_field": {"x": 1}}],
        "another_future_field": true}))
    .unwrap();
    assert!(today.problems().is_ok());
    let pin = today.component("pin").unwrap();
    assert!(pin.rows.is_empty() && today.suppliers.is_empty());
    assert!(pin.row_standards(&[]).is_empty());
    let written = serde_json::to_value(&today).unwrap();
    assert_eq!(written.get("suppliers"), None);
    assert_eq!(written["components"][0].get("rows"), None);
}

#[test]
fn library_check_refuses_an_unknown_supplier() {
    let scratch = Scratch::new("library-rows-check");
    let cache = LibraryCache::new(scratch.join("cache"));
    let good = scratch.join("good");
    write_library(&good, &tagged_manifest("test-screws"), false);
    let answer = library_command(&cache, None, json!({"cmd": "library_check", "dir": good}));
    assert_eq!(answer["errors"], json!([]), "{answer}");
    // An unknown supplier's article, a row the design does not have.
    let bad = scratch.join("bad");
    let mut manifest = tagged_manifest("test-screws");
    manifest["components"][0]["rows"]["M6x10"]["supplier_parts"][0]["supplier"] = json!("wurth");
    manifest["components"][0]["rows"]["M7x99"] = json!({"standards": ["DIN 912"]});
    write_library(&bad, &manifest, false);
    let answer = library_command(&cache, None, json!({"cmd": "library_check", "dir": bad}));
    assert_eq!(answer["ok"], false, "{answer}");
    let errors = answer["errors"].to_string();
    assert!(
        errors.contains("the supplier wurth is not one of the library's suppliers"),
        "{errors}"
    );
    assert!(
        errors.contains(
            "iso4762: rows names M7x99, which is no configuration row of screws/iso4762.mitcad"
        ),
        "{errors}"
    );
}

#[test]
fn show_configure_and_search_answer_the_rows_standards_and_suppliers() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("library-rows-show");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("screws");
    write_library(&dir, &tagged_manifest("test-screws"), true);
    let url = slashes(&dir);
    let fetched = library_command(
        &cache,
        Some(&cli),
        json!({"cmd": "library_fetch", "url": url}),
    );
    assert_eq!(fetched["error"], Value::Null, "{fetched}");

    // library_show: each row's standards and articles, the component's
    // standards and suppliers.
    let shown = library_command(&cache, None, json!({"cmd": "library_show", "url": url}));
    let component = &shown["components"][0];
    assert_eq!(
        component["standards"],
        json!(["ISO 4762", "DIN 912", "non-standard"]),
        "{component}"
    );
    assert_eq!(component["suppliers"][0]["name"], "Acme");
    assert_eq!(component["suppliers"][1]["id"], "bolts-r-us");
    let rows = component["configurations"]["rows"].as_array().unwrap();
    let row = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap().clone();
    assert_eq!(row("M6x8")["standards"], json!(["DIN 912"]));
    assert_eq!(row("M6x10")["supplier_parts"][1]["part_number"], "BRU-610");
    assert_eq!(
        row("M6x10")["supplier_parts"][1]["supplier_name"],
        "Bolts R Us"
    );
    assert_eq!(row("M6x6")["standards"], json!(["non-standard"]));
    assert_eq!(
        shown["manifest"]["suppliers"][0]["url"],
        "https://acme.example.org"
    );

    // library_configure: the designation follows the standard asked for.
    let configure = |config: &str, standard: Option<&str>| {
        let mut command = json!({"cmd": "library_configure", "url": url, "component": "iso4762",
                                 "config": config});
        if let Some(standard) = standard {
            command["standard"] = json!(standard);
        }
        library_command(&cache, None, command)
    };
    let all = configure("M6x10", None);
    assert_eq!(all["designation"], "ISO 4762 M6x10", "{all}");
    assert_eq!(all["standard"], "ISO 4762");
    assert_eq!(all["supplier_parts"].as_array().unwrap().len(), 2);
    let din = configure("M6x10", Some("DIN 912"));
    assert_eq!(din["designation"], "DIN 912 M6x10", "{din}");
    assert_eq!(din["standard"], "DIN 912");
    let rows = din["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1]["name"], "M6x8");
    assert_eq!(rows[1]["select"]["Length"], "8");
    assert_eq!(rows[1]["standards"], json!(["DIN 912"]));
    let odd = configure("M6x6", Some("DIN 912"));
    assert_eq!(odd["designation"], "M6x6 (non-standard)", "{odd}");

    // library_search: the components a supplier has articles of; their
    // suppliers and standards.
    let search = |command: Value| library_command(&cache, None, command)["components"].clone();
    let found = search(json!({"cmd": "library_search", "supplier": "bolts-r-us"}));
    assert_eq!(found.as_array().unwrap().len(), 1, "{found}");
    assert_eq!(found[0]["suppliers"][1]["id"], "bolts-r-us");
    assert_eq!(found[0]["standards"][0], "ISO 4762");
    let found = search(json!({"cmd": "library_search", "supplier": "Acme"}));
    assert_eq!(found.as_array().unwrap().len(), 1, "{found}");
    let found = search(json!({"cmd": "library_search", "supplier": "nobody"}));
    assert_eq!(found, json!([]));
    // A supplier's part number finds its component.
    let found = search(json!({"cmd": "library_search", "part_number": "bru-610"}));
    assert_eq!(found[0]["id"], "iso4762", "{found}");
}

#[test]
fn a_clone_of_a_sources_repository_is_left_out() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("library-rows-clones");
    let cache = LibraryCache::new(scratch.join("cache"));
    // The parts repository: v1.0.0 was the fastener library
    // `test-fasteners`; v2.0.0 is `test-parts`, which replaces it.
    let parts = scratch.join("parts");
    write_library(&parts, &tagged_manifest("test-fasteners"), true);
    let v1 = tip(&parts, "v1.0.0^{}");
    let mut manifest = tagged_manifest("test-parts");
    manifest["replaces"] = json!(["test-fasteners"]);
    fs::write(parts.join("mitcad-library.json"), manifest.to_string()).unwrap();
    git(&parts, &["commit", "-q", "-am", "One library of parts"]).unwrap();
    git(&parts, &["tag", "v2.0.0"]).unwrap();
    // A clone of the old fastener library, never moved past v1.0.0 (a
    // source the user had before).
    let old = scratch.join("old-fasteners");
    git(&parts, &["clone", "-q", &slashes(&parts), &slashes(&old)]).unwrap();
    git(&old, &["reset", "-q", "--hard", &v1]).unwrap();
    git(&old, &["tag", "-d", "v2.0.0"]).unwrap();
    for dir in [&parts, &old] {
        let fetched = library_command(
            &cache,
            Some(&cli),
            json!({"cmd": "library_fetch", "url": slashes(dir)}),
        );
        assert_eq!(fetched["error"], Value::Null, "{fetched}");
    }
    // The enabled source: the parts repository.
    let sources = json!([slashes(&parts)]);
    let answer = library_command(
        &cache,
        None,
        json!({"cmd": "library_search", "sources": sources}),
    );
    let ids = |key: &str| -> Vec<String> {
        answer[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                v.get("library")
                    .or_else(|| v.get("id"))
                    .and_then(Value::as_str)
                    .unwrap()
                    .to_owned()
            })
            .collect()
    };
    // Only the parts library's screw: no group of the old clone's.
    assert_eq!(ids("components"), ["test-parts"], "{answer}");
    let left: Vec<&str> = answer["left_out"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["text"].as_str().unwrap())
        .collect();
    assert!(
        left.iter()
            .any(|t| t.starts_with("test-fasteners left out: superseded by test-parts")),
        "{left:?}"
    );
    assert_eq!(left.len(), 1, "{left:?}");

    // Without `replaces`: the same repository as a source's, whose clone
    // has the old clone's commit.
    let mut plain = tagged_manifest("test-parts");
    plain["name"] = json!("Test parts");
    fs::write(parts.join("mitcad-library.json"), plain.to_string()).unwrap();
    git(&parts, &["commit", "-q", "-am", "No replaces"]).unwrap();
    git(&parts, &["tag", "v2.1.0"]).unwrap();
    let fetched = library_command(
        &cache,
        Some(&cli),
        json!({"cmd": "library_fetch", "url": slashes(&parts)}),
    );
    assert_eq!(fetched["error"], Value::Null, "{fetched}");
    let answer = library_command(
        &cache,
        None,
        json!({"cmd": "library_search", "sources": sources}),
    );
    let texts = answer["left_out"].to_string();
    assert!(
        texts.contains("test-fasteners left out: same repository as "),
        "{texts}"
    );
    assert_eq!(
        answer["components"].as_array().unwrap().len(),
        1,
        "{answer}"
    );
}

#[test]
fn supplier_shops_and_links_follow_the_region() {
    let scratch = Scratch::new("library-rows-shops");
    let cache = LibraryCache::new(scratch.join("cache"));
    // The list: the regions with shops, each supplier's shops and part
    // number form, and the region of the locale.
    let shops = library_command(
        &cache,
        None,
        json!({"cmd": "supplier_shops", "locale": "fi_FI"}),
    );
    assert_eq!(shops["default_region"], "FI", "{shops}");
    let regions = shops["regions"].as_array().unwrap();
    for region in [
        json!({"id": "FI", "name": "Finland"}),
        json!({"id": "GB", "name": "United Kingdom"}),
        json!({"id": "NL", "name": "Netherlands"}),
        json!({"id": "US", "name": "United States"}),
    ] {
        assert!(regions.contains(&region), "{region}: {shops}");
    }
    let wurth = shops["suppliers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "wurth")
        .unwrap();
    assert_eq!(wurth["shops"][0]["region"], "FI");
    let none = library_command(
        &cache,
        None,
        json!({"cmd": "supplier_shops", "locale": "sv_SE"}),
    );
    assert_eq!(none["default_region"], "");
    assert_eq!(none.get("chosen"), None);
    // The shops chosen that sell in the region.
    let chosen = library_command(
        &cache,
        None,
        json!({"cmd": "supplier_shops", "region": "FI", "shops": ["acme", "wurth"]}),
    );
    assert_eq!(chosen["chosen"], json!(["wurth"]));

    // Articles: Würth's linked in FI, an unknown supplier's and Etra's
    // (no shop) as they were; nothing in another region.
    let parts = json!([
        {"supplier": "wurth", "supplier_name": "Würth", "part_number": "0084 6 8", "material": "8.8"},
        {"supplier": "acme", "part_number": "A 6 8"},
        {"supplier": "etra", "part_number": "701200206008"}
    ]);
    let answer = library_command(
        &cache,
        None,
        json!({"cmd": "supplier_links", "region": "FI", "parts": parts}),
    );
    assert_eq!(
        answer["parts"][0]["product_url"],
        "https://eshop.wurth.fi/product/00846%20%208.sku/fi/FI/EUR/",
        "{answer}"
    );
    assert_eq!(answer["parts"][0]["shop"], "Würth eShop");
    assert_eq!(answer["parts"][1], parts[1]);
    assert_eq!(answer["parts"][2], parts[2]);
    let elsewhere = library_command(
        &cache,
        None,
        json!({"cmd": "supplier_links", "region": "SE", "parts": parts}),
    );
    assert_eq!(elsewhere["parts"], parts);

    // The same article in the shops of two other regions (mitcad#6167).
    let screw = json!([{"supplier": "wurth", "part_number": "0084 6 20"}]);
    for (region, url) in [
        (
            "GB",
            "https://eshop.wurth.co.uk/product/00846%20%2020.sku/en/GB/GBP/",
        ),
        (
            "NL",
            "https://eshop.wurth.nl/-/00846%20%2020.sku/nl/NL/EUR/",
        ),
    ] {
        let answer = library_command(
            &cache,
            None,
            json!({"cmd": "supplier_links", "region": region, "parts": screw}),
        );
        assert_eq!(answer["parts"][0]["product_url"], url, "{answer}");
        assert_eq!(answer["parts"][0]["shop"], "Würth eShop");
    }

    // Parts list rows: each with its articles' links, once each.
    let rows = json!([
        {"designation": "ISO 4762 M6x8", "supplier_parts": [
            {"supplier": "wurth", "part_number": "0084 6 8"},
            {"supplier": "wurth", "part_number": "0084 6 8", "material": "A2"},
            {"supplier": "etra", "part_number": "701200206008"}]},
        {"designation": "Pin"}
    ]);
    let answer = library_command(
        &cache,
        None,
        json!({"cmd": "supplier_links", "region": "FI", "rows": rows}),
    );
    assert_eq!(
        answer["rows"][0]["product_urls"],
        json!(["https://eshop.wurth.fi/product/00846%20%208.sku/fi/FI/EUR/"]),
        "{answer}"
    );
    assert_eq!(
        answer["rows"][0]["supplier_parts"][2].get("product_url"),
        None
    );
    assert_eq!(answer["rows"][1]["product_urls"], json!([]));
    assert_eq!(answer["rows"][1].get("supplier_parts"), None);
}

#[test]
fn an_articles_region_is_a_region_code() {
    let mut tagged = tagged_manifest("test-screws");
    tagged["components"][0]["rows"]["M6x8"]["supplier_parts"][0]["region"] = json!("FI");
    let manifest: Manifest = serde_json::from_value(tagged.clone()).unwrap();
    assert_eq!(manifest.problems().errors, Vec::<String>::new());
    let screw = manifest.component("iso4762").unwrap();
    assert_eq!(screw.rows["M6x8"].supplier_parts[0].region, "FI");
    // Written back as read.
    let again = serde_json::to_value(&manifest).unwrap();
    assert_eq!(
        again["components"][0]["rows"]["M6x8"]["supplier_parts"][0]["region"],
        "FI"
    );
    // A region that is no code: an error.
    tagged["components"][0]["rows"]["M6x8"]["supplier_parts"][0]["region"] = json!("Finland");
    let manifest: Manifest = serde_json::from_value(tagged).unwrap();
    let errors = manifest.problems().errors.join("\n");
    assert!(
        errors.contains(
            "iso4762: the row M6x8's supplier_parts[0]: region Finland is no region code \
             (two letters A-Z: FI)"
        ),
        "{errors}"
    );
}

/// mitcad#6313: the libraries record no pack sizes. A manifest that has
/// them, whatever they are, is read as one with any unknown field: without
/// a problem, and written back without them.
#[test]
fn an_articles_pack_sizes_are_an_unknown_field() {
    let mut tagged = tagged_manifest("test-screws");
    let plain: Manifest = serde_json::from_value(tagged.clone()).unwrap();
    let article = &mut tagged["components"][0]["rows"]["M6x8"]["supplier_parts"][0];
    article["packs"] = json!({"Finland": [0]});
    article["future_field"] = json!(1);
    let manifest: Manifest = serde_json::from_value(tagged).unwrap();
    assert_eq!(manifest.problems().errors, plain.problems().errors);
    assert_eq!(manifest.problems().warnings, plain.problems().warnings);
    assert_eq!(
        serde_json::to_value(&manifest).unwrap(),
        serde_json::to_value(&plain).unwrap()
    );
}

/// mitcad#6166: the order list of rows given to the library command, of
/// two designs, as the window's Project scope asks it.
#[test]
fn an_order_list_sums_the_rows_of_several_designs() {
    let scratch = Scratch::new("library-rows-order");
    let cache = LibraryCache::new(scratch.join("cache"));
    let row = |design: &str, quantity: usize| {
        json!({"design": design, "design_path": format!("{design}.mitcad"), "order_parts": [
            {"name": "M6x20", "designation": "M6x20", "quantity": quantity, "owner": "C1",
             "bom_structure": "Purchased", "supplier_parts": [
                {"supplier": "wurth", "supplier_name": "Würth", "part_number": "0084 6 20"}]}]})
    };
    let answer = library_command(
        &cache,
        None,
        json!({"cmd": "order_list", "region": "FI", "shops": ["wurth"],
               "rows": [row("base", 4), row("lid", 3)]}),
    );
    assert_eq!(answer["supplier"]["name"], "Würth", "{answer}");
    assert_eq!(answer["lines"].as_array().unwrap().len(), 1);
    assert_eq!(answer["lines"][0]["shop_part_number"], "00846  20");
    assert_eq!(answer["lines"][0]["pieces"], 7);
    assert_eq!(answer["lines"][0]["parts"][1]["design"], "lid");
}

/// mitcad#6313: a supplier whose part numbers are packs, by the library
/// command as the window asks it: 25 pieces wait for their packs, and packs
/// typed for another number of pieces are not used.
#[test]
fn an_order_list_by_packs_waits_for_the_packs() {
    let scratch = Scratch::new("library-rows-order-packs");
    let cache = LibraryCache::new(scratch.join("cache"));
    let ask = |packs: Value| {
        library_command(
            &cache,
            None,
            json!({"cmd": "order_list", "supplier": "acme", "pack_suppliers": ["acme"],
                   "packs": packs, "rows": [{"order_parts": [
                {"name": "Rivet", "designation": "Rivet", "quantity": 25,
                 "bom_structure": "Purchased", "supplier_parts": [
                    {"supplier": "acme", "supplier_name": "Acme", "part_number": "R-4"}]}]}]}),
        )
    };
    for packs in [
        json!([]),
        json!([{"part_number": "R-4", "packs": 2, "pieces": 20}]),
    ] {
        let list = ask(packs);
        assert_eq!(list["supplier"]["numbers_are_packs"], true, "{list}");
        assert_eq!(list["lines"][0]["pieces"], 25);
        assert_eq!(list["lines"][0]["packs"], Value::Null, "{list}");
        assert_eq!(list["lines"][0]["unresolved"], true);
        assert_eq!(list["totals"]["unresolved"], 1);
    }
    let list = ask(json!([{"part_number": "R-4", "packs": 3, "pieces": 25}]));
    assert_eq!(list["lines"][0]["packs"], 3, "{list}");
    assert_eq!(list["lines"][0]["unresolved"], false);
    assert_eq!(list["totals"]["unresolved"], 0);
    // The pack of the user's own part numbers, as the rows carry it
    // (mitcad#6391).
    let list = library_command(
        &cache,
        None,
        json!({"cmd": "order_list", "supplier": "acme", "pack_suppliers": ["acme"],
               "rows": [{"order_parts": [
            {"name": "Rivet", "designation": "Rivet", "quantity": 25,
             "bom_structure": "Purchased", "supplier_parts": [
                {"supplier": "acme", "supplier_name": "Acme", "part_number": "R-4",
                 "own": true, "pack": 10}]}]}]}),
    );
    assert_eq!(list["lines"][0]["pack"], 10, "{list}");
    assert_eq!(list["lines"][0]["packs"], 3, "{list}");
    assert_eq!(list["lines"][0]["unresolved"], false);
}
