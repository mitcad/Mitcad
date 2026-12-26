// SPDX-License-Identifier: MIT
//! The parameters as CSV (mitcad#666, `document/parameters_csv.rs`): the
//! `parameters_csv` query (Mitcad's table, of chosen kinds of parameters
//! with `kinds`, mitcad#6294), the `parameters_csv_preview`
//! query (what an import would do) and the `import_parameters_csv`
//! command. The CSV is the text itself: the application reads and writes
//! the file. See `reference/parameters.md`, "Parameters as CSV".

use mitcad_model_commands::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::expr::ParamKind;
use mitcad_model::kernel::Kernel;
use mitcad_model_commands::CsvImport;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(super) enum ParametersCsvCommand {
        "import_parameters_csv" => ImportParametersCsv {
            /// The CSV text: Mitcad's table or the `.f3d` application's
            /// parameter table.
            csv: String,
        },
    }
}

/// A kind of parameter, as the table's `kind` column writes it.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    User,
    Model,
    Reference,
    Linked,
}

impl From<Kind> for ParamKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::User => Self::User,
            Kind::Model => Self::Model,
            Kind::Reference => Self::Reference,
            Kind::Linked => Self::Linked,
        }
    }
}

/// Which parameters the exported table holds (mitcad#6294).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ParametersCsvExportQuery {
    /// Only the parameters of these kinds; every parameter when left out.
    #[serde(default)]
    kinds: Option<Vec<Kind>>,
}

/// The CSV text a preview reads.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ParametersCsvQuery {
    csv: String,
}

/// An import's outcome as JSON: `format`, the counts and `rows`.
fn outcome_json(outcome: &CsvImport) -> Value {
    let mut value = serde_json::to_value(outcome).unwrap_or_else(|_| json!({}));
    value["summary"] = json!(outcome.summary());
    value
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait ParametersCsvOps<K: Kernel> {
    fn run_parameters_csv_command(
        &mut self,
        command: ParametersCsvCommand,
    ) -> Result<Value, ApiError>;

    /// The `parameters_csv` query: Mitcad's table and the number of
    /// parameters in it; with `kinds` also how many of them use a parameter
    /// the table leaves out.
    fn parameters_csv_json(&self, query: &ParametersCsvExportQuery) -> Value;

    /// The `parameters_csv_preview` query.
    fn parameters_csv_preview_json(&self, query: &ParametersCsvQuery) -> Result<Value, ApiError>;
}

impl<K: Kernel> ParametersCsvOps<K> for Document<K> {
    fn run_parameters_csv_command(
        &mut self,
        command: ParametersCsvCommand,
    ) -> Result<Value, ApiError> {
        Ok(match command {
            ParametersCsvCommand::ImportParametersCsv { csv } => {
                let revision = self.revision();
                let mut answer = outcome_json(&self.import_parameters_csv(&csv)?);
                // The cascade of configuration rules (mitcad#799).
                if self.revision() != revision && !self.configuration_moves().is_empty() {
                    answer["moves"] = super::configurations::moves_json(self.configuration_moves());
                }
                answer
            }
        })
    }

    fn parameters_csv_json(&self, query: &ParametersCsvExportQuery) -> Value {
        let kinds: Option<Vec<ParamKind>> = query
            .kinds
            .as_ref()
            .map(|kinds| kinds.iter().copied().map(ParamKind::from).collect());
        let table = self.export_parameters_csv(kinds.as_deref());
        let mut answer = json!({"csv": table.csv, "parameters": table.parameters});
        if kinds.is_some() {
            answer["use_left_out"] = json!(table.use_left_out);
        }
        answer
    }

    fn parameters_csv_preview_json(&self, query: &ParametersCsvQuery) -> Result<Value, ApiError> {
        Ok(outcome_json(&self.preview_parameters_csv(&query.csv)?))
    }
}

#[cfg(test)]
mod tests {
    use mitcad_model_commands::prelude::*;
    use serde_json::{Value, json};

    use crate::DocumentApi;
    use mitcad_model::Document;
    use mitcad_model::test_support::block;
    use mitcad_model::testing::MockKernel;

    fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
        let result = doc
            .command(&command.to_string())
            .unwrap_or_else(|e| panic!("{command}: {e}"));
        serde_json::from_str(&result).unwrap()
    }

    fn query(doc: &Document<MockKernel>, query: Value) -> Value {
        serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
    }

    #[test]
    fn export_preview_and_import_through_the_api() {
        let mut b = block();
        let doc = &mut b.doc;
        let exported = query(doc, json!({"query": "parameters_csv"}));
        assert_eq!(exported["parameters"], 3);
        let csv = exported["csv"].as_str().unwrap().to_owned();
        assert!(
            csv.starts_with(
                "name,kind,unit,expression,value,comment,favorite,min,max,step,strict,values\r\n"
            ),
            "{csv}"
        );
        assert!(csv.contains("\r\nd1,model,mm,60 mm,60,"), "{csv}");

        let table = "Name,Unit,Expression,Value,Comments,Favorite\n\
                     d1,mm,Width + 5 mm,35,,false\n\
                     Width,mm,30 mm,30,\"Outer width, without the flange\",true\n";
        let undo_before = query(doc, json!({"query": "document"}))["undo_depth"].clone();
        let preview = query(
            doc,
            json!({"query": "parameters_csv_preview", "csv": table}),
        );
        assert_eq!(preview["format"], "parameter_table");
        assert_eq!(preview["summary"], "1 to add, 1 to change");
        assert_eq!(preview["rows"][0]["action"], "change");
        assert_eq!(preview["rows"][0]["changes"], json!(["expression"]));
        assert_eq!(preview["rows"][0]["value"], 35.0);
        assert_eq!(preview["rows"][1]["action"], "add");
        // The preview changed nothing.
        assert_eq!(
            query(doc, json!({"query": "document"}))["undo_depth"],
            undo_before
        );
        assert!(doc.parameters().find("Width").is_none());

        let done = command(doc, json!({"cmd": "import_parameters_csv", "csv": table}));
        assert_eq!(done["summary"], "1 to add, 1 to change");
        assert_eq!(done["error"], Value::Null);
        assert_eq!(
            query(doc, json!({"query": "document"}))["undo"],
            "Import Parameters"
        );
        let params = query(doc, json!({"query": "parameters"}));
        let width = params
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "Width")
            .unwrap();
        assert_eq!(width["comment"], "Outer width, without the flange");
        assert_eq!(width["favorite"], true);

        // Not a parameter CSV: refused with the reason, nothing changes.
        let error = doc
            .query(&json!({"query": "parameters_csv_preview", "csv": "a,b\n1,2\n"}).to_string())
            .unwrap_err();
        assert!(error.0.contains("no name column"), "{error}");
        let error = doc
            .command(&json!({"cmd": "import_parameters_csv", "csv": ""}).to_string())
            .unwrap_err();
        assert_eq!(error.0, "the CSV file is empty");
    }

    /// The rows of a table as (name, kind), in the file's order.
    fn kinds_of(csv: &str) -> Vec<(String, String)> {
        mitcad_model::parameters_csv::parse(csv)
            .unwrap()
            .rows
            .into_iter()
            .map(|row| (row.name, row.kind.unwrap_or_default()))
            .collect()
    }

    /// The user parameters alone, for another design (mitcad#6294, GitHub
    /// mitcad/Mitcad#1891).
    #[test]
    fn user_parameters_alone_go_to_another_design() {
        let mut b = block();
        let doc = &mut b.doc;
        // A driven dimension: a reference parameter.
        command(
            doc,
            json!({"cmd": "sketch.add_dimension", "sketch": "F1", "driven": true,
                   "dimension": {"type": "length", "line": "c3"}}),
        );
        let reference = query(doc, json!({"query": "parameters"}))
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["kind"] == "reference")
            .expect("the driven dimension's parameter")["name"]
            .as_str()
            .unwrap()
            .to_owned();
        for add in [
            json!({"cmd": "add_parameter", "name": "Gap", "unit": "mm", "expression": "3 mm"}),
            json!({"cmd": "add_parameter", "name": "Width", "unit": "mm", "expression": "30 mm",
                   "comment": "Outer width, nominal", "min": "10", "max": "Gap * 20"}),
            json!({"cmd": "add_parameter", "name": "Half", "unit": "mm", "expression": "Width / 2"}),
            json!({"cmd": "add_parameter", "name": "Deep", "unit": "mm", "expression": "d1 + 5 mm"}),
            json!({"cmd": "add_parameter", "name": "Seen", "unit": "mm",
                   "expression": format!("{reference} * 2")}),
            json!({"cmd": "add_parameter", "name": "Capped", "unit": "mm", "expression": "8 mm",
                   "max": "d2"}),
        ] {
            command(doc, add);
        }
        command(
            doc,
            json!({"cmd": "set_parameter", "name": "Width", "published": true}),
        );

        // Without `kinds`: every parameter, the answer as before.
        let all = query(doc, json!({"query": "parameters_csv"}));
        assert_eq!(all["csv"], doc.parameters_csv());
        assert_eq!(all["parameters"], doc.parameters().len());
        assert_eq!(all.as_object().unwrap().len(), 2, "{all}");
        let every = kinds_of(all["csv"].as_str().unwrap());
        assert_eq!(every.len(), doc.parameters().len());
        for kind in ["user", "model", "reference"] {
            assert!(every.iter().any(|(_, k)| k == kind), "no {kind}: {every:?}");
        }

        // The user parameters alone: the same header and the same rows as
        // in the whole table.
        let users = query(doc, json!({"query": "parameters_csv", "kinds": ["user"]}));
        let csv = users["csv"].as_str().unwrap().to_owned();
        assert_eq!(users["parameters"], 6);
        let names: Vec<String> = kinds_of(&csv)
            .into_iter()
            .map(|(name, kind)| {
                assert_eq!(kind, "user", "{name}");
                name
            })
            .collect();
        assert_eq!(names, ["Gap", "Width", "Half", "Deep", "Seen", "Capped"]);
        let whole: Vec<&str> = all["csv"].as_str().unwrap().lines().collect();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], whole[0]);
        assert!(lines.iter().all(|line| whole.contains(line)), "{csv}");
        assert!(
            csv.contains(
                "\r\nWidth,user,mm,30 mm,30,\"Outer width, nominal\",true,10,Gap * 20,,false,\r\n"
            ),
            "{csv}"
        );
        // Deep uses a model parameter, Seen a reference one and Capped a
        // model one in its maximum; Half and Width use only user parameters.
        assert_eq!(users["use_left_out"], 3);

        // Several kinds, and none of one that is no kind.
        let features = query(
            doc,
            json!({"query": "parameters_csv", "kinds": ["model", "reference"]}),
        );
        assert_eq!(features["parameters"], every.len() - 6);
        assert_eq!(features["use_left_out"], 0);
        assert!(
            doc.query(&json!({"query": "parameters_csv", "kinds": ["feature"]}).to_string())
                .is_err()
        );

        // Into another design with parameters d1, d2, d3 of its own and a
        // user parameter Width: only user parameters are added or changed
        // (Seen takes its value: its reference parameter is not there).
        let mut other = block();
        let other = &mut other.doc;
        command(
            other,
            json!({"cmd": "add_parameter", "name": "Width", "unit": "mm", "expression": "12 mm"}),
        );
        let before = kinds_of(&other.parameters_csv());
        let model_rows = |doc: &Document<MockKernel>| {
            query(
                doc,
                json!({"query": "parameters_csv", "kinds": ["model", "reference"]}),
            )["csv"]
                .clone()
        };
        let features = model_rows(other);
        let done = command(other, json!({"cmd": "import_parameters_csv", "csv": csv}));
        assert_eq!(done["added"], 5, "{done}");
        assert_eq!(done["changed"], 1, "{done}");
        assert_eq!(model_rows(other), features);
        let after = kinds_of(&other.parameters_csv());
        assert_eq!(after.len(), before.len() + 5);
        assert!(
            after
                .iter()
                .filter(|row| !before.contains(row))
                .all(|(_, kind)| kind == "user"),
            "{after:?}"
        );
    }

    /// A design without user parameters: the header alone.
    #[test]
    fn no_user_parameters_give_the_header_alone() {
        let b = block();
        let users = query(
            &b.doc,
            json!({"query": "parameters_csv", "kinds": ["user"]}),
        );
        assert_eq!(users["parameters"], 0);
        assert_eq!(users["use_left_out"], 0);
        assert_eq!(users["csv"].as_str().unwrap().lines().count(), 1);
    }
}
