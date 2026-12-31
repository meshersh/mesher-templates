//! A starting point for a workflow: it asks the time connector what time it
//! is, greets with the answer, and falls back to a plain message if that
//! fails. Rename it, then replace each step with your own.
//!
//! A step is a function that returns a `Result`: `Ok` takes the ok path of
//! the manifest, `Err` the error path. Each says what to call next (the
//! host makes the calls, in parallel if there are several, and gives each
//! result to the step named in `then`) or ends the branch with a value. A
//! workflow has no network: it only handles results. Either path may say
//! what the step did in a line for people (`.summary(…)`): the run shows
//! it beside its status, such as `7 rows imported` or why it failed.
//!
//! `retries` in a step's manifest entry (here 1, at most 3) makes a call the
//! step asked for again when it fails, after one second, two and four, before
//! the error goes to `catch`. A step may also wait: `Next::new().wait("paid",
//! "ship").timeout(300).catch("refund")` parks the branch until the event
//! `paid` is sent to the run (the `sendEvent` tool), `Next::new().sleep(60,
//! "ship")` until a minute has passed.
//!
//! **Settings** are what a run needs to know that is neither its input nor
//! a secret: which time zone, which channel, which model. The manifest's
//! `workflow.settings` is their JSON Schema; the host keeps one object per
//! profile, checks it against the schema when it is saved, and gives every
//! run a snapshot of it, defaults applied, as `step.run.settings`, whatever
//! started the run (by hand, a schedule or an intake). Read them whole with
//! `step.settings_as::<T>()` or one at a time with
//! `step.setting_at::<T>("/timeZone")`; both fail with the JSON pointer of
//! what is missing or does not fit. Credentials never go in settings: they
//! belong to connectors.
//!
//! **`workflow.json`**, next to `manifest.json`, is the package an import
//! reads: the connectors to install, the intakes and schedules that start the
//! workflow, a settings example and example inputs (`examples/`). The tests
//! below check it with the same rules mesher's import runs.

use mesher_sdk::workflow::{self, Next, Step, StepFn, StepResult};
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Deserialize;
use serde_json::json;

mesher_sdk::manifest!("manifest.json");

/// The workflow.
#[derive(Debug)]
pub struct Starter;

/// The step functions the manifest names.
const STEPS: &[(&str, StepFn)] = &[("fetch", fetch), ("greet", greet), ("fallback", fallback)];

impl Connector for Starter {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        workflow::route(&request, STEPS)
    }
}

mesher_sdk::export_connector!(Starter);

/// The settings `greet` reads whole, as the manifest's `workflow.settings`
/// describes them. The host applies the schema's defaults; `serde(default)`
/// covers a run whose settings lack them all the same.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    #[serde(default)]
    greeting: Greeting,
}

/// `/greeting`.
#[derive(Debug, Deserialize)]
struct Greeting {
    #[serde(default = "Greeting::default_word")]
    word: String,
}

impl Greeting {
    fn default_word() -> String {
        "Hello".into()
    }
}

impl Default for Greeting {
    fn default() -> Self {
        Self {
            word: Self::default_word(),
        }
    }
}

/// The first step gets the run's input. With no time zone in it, the
/// setting at `/timeZone` (`UTC` by default) is asked for.
#[allow(clippy::needless_pass_by_value)]
fn fetch(step: Step) -> StepResult {
    let zone = match step.run.input["timeZone"].as_str() {
        Some(zone) => zone.to_owned(),
        None => step.setting_at::<String>("/timeZone")?,
    };
    Ok(Next::new()
        .call("time", "now", json!({"timeZone": zone}), "greet")
        .catch("fallback"))
}

/// The call went well: its result is the time. The settings choose the
/// word; settings that do not fit fail the step, naming the one at fault.
#[allow(clippy::needless_pass_by_value)]
fn greet(step: Step) -> StepResult {
    let settings: Settings = step.settings_as()?;
    let word = settings.greeting.word;
    let time = step.result["iso"].as_str().unwrap_or("now");
    Ok(
        Next::done(json!({"greeting": format!("{word}! It is {time}.")}))
            .summary(format!("Greeted with the time: {time}")),
    )
}

/// The call failed: the error path got its message. A fallback should not
/// fail in turn, so settings that do not fit give way to the defaults.
#[allow(clippy::needless_pass_by_value, clippy::unnecessary_wraps)]
fn fallback(step: Step) -> StepResult {
    let word = step
        .settings_as::<Settings>()
        .unwrap_or_default()
        .greeting
        .word;
    let why = step.error.unwrap_or_default();
    Ok(
        Next::done(json!({"greeting": format!("{word}!"), "note": why}))
            .summary("Greeted without the time: the time connector failed"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// What step `tool` answers for a run with `input` and `settings`.
    #[allow(clippy::needless_pass_by_value)]
    fn step(
        tool: &str,
        input: Value,
        settings: Option<Value>,
        result: Value,
        error: Option<&str>,
    ) -> Value {
        let mut run = json!({"id": "r", "input": input});
        if let Some(settings) = settings {
            run["settings"] = settings;
        }
        let body = json!({
            "run": run,
            "step": tool,
            "result": result,
            "error": error,
            "state": null
        });
        let request = ToolRequest {
            tool: tool.into(),
            body: body.to_string(),
            ..ToolRequest::default()
        };
        let response = Starter::call_tool(request).unwrap();
        serde_json::from_str(&response.structured.unwrap()).unwrap()
    }

    /// Step `tool` of a run in Berlin with no settings, as an older host
    /// sends it.
    fn run(tool: &str, result: Value, error: Option<&str>) -> Value {
        step(
            tool,
            json!({"timeZone": "Europe/Berlin"}),
            None,
            result,
            error,
        )
    }

    #[test]
    fn asks_for_the_time_in_the_zone_of_the_input() {
        let out = run("fetch", Value::Null, None);
        assert_eq!(out["status"], "ok");
        assert_eq!(out["calls"][0]["tool"], "now");
        assert_eq!(out["calls"][0]["input"]["timeZone"], "Europe/Berlin");
        assert_eq!(out["calls"][0]["then"], "greet");
        assert_eq!(out["calls"][0]["catch"], "fallback");
    }

    #[test]
    fn asks_for_the_zone_of_the_settings_when_the_input_names_none() {
        let out = step(
            "fetch",
            json!({}),
            Some(json!({"timeZone": "Europe/Istanbul"})),
            Value::Null,
            None,
        );
        assert_eq!(out["status"], "ok");
        assert_eq!(out["calls"][0]["input"]["timeZone"], "Europe/Istanbul");

        // The host applies the schema's default, UTC; settings without it
        // fail the step and say what is missing.
        let out = step("fetch", json!({}), Some(json!({})), Value::Null, None);
        assert_eq!(out["status"], "err");
        assert_eq!(
            out["message"],
            "the settings have nothing at \"/timeZone\", which step fetch needs"
        );
        let out = step(
            "fetch",
            json!({}),
            Some(json!({"timeZone": 3})),
            Value::Null,
            None,
        );
        assert_eq!(out["status"], "err");
        assert!(
            out["message"]
                .as_str()
                .unwrap()
                .starts_with("the setting at \"/timeZone\" does not fit step fetch: "),
            "{out}"
        );
    }

    #[test]
    fn greets_with_the_time_or_without_it() {
        let out = run("greet", json!({"iso": "2026-10-10T12:00:00Z"}), None);
        assert_eq!(
            out["done"]["greeting"],
            "Hello! It is 2026-10-10T12:00:00Z."
        );
        assert_eq!(
            out["summary"],
            "Greeted with the time: 2026-10-10T12:00:00Z"
        );
        let out = run("fallback", Value::Null, Some("no clock"));
        assert_eq!(out["done"]["greeting"], "Hello!");
        assert_eq!(out["done"]["note"], "no clock");
        assert_eq!(
            out["summary"],
            "Greeted without the time: the time connector failed"
        );
        assert_eq!(
            run("greet", json!({}), None)["done"]["greeting"],
            "Hello! It is now."
        );
        assert_eq!(run("fallback", Value::Null, None)["done"]["note"], "");
    }

    #[test]
    fn greets_with_the_word_of_the_settings() {
        let settings = json!({"timeZone": "UTC", "greeting": {"word": "Merhaba"}});
        let out = step(
            "greet",
            json!({}),
            Some(settings.clone()),
            json!({"iso": "2026-10-10T12:00:00Z"}),
            None,
        );
        assert_eq!(
            out["done"]["greeting"],
            "Merhaba! It is 2026-10-10T12:00:00Z."
        );
        let out = step(
            "fallback",
            json!({}),
            Some(settings),
            Value::Null,
            Some("x"),
        );
        assert_eq!(out["done"]["greeting"], "Merhaba!");
        // A greeting with no word takes the default.
        let out = step(
            "greet",
            json!({}),
            Some(json!({"greeting": {}})),
            json!({}),
            None,
        );
        assert_eq!(out["done"]["greeting"], "Hello! It is now.");
    }

    #[test]
    fn settings_that_do_not_fit_fail_greet_but_not_fallback() {
        let settings = json!({"greeting": {"word": 5}});
        let out = step("greet", json!({}), Some(settings.clone()), json!({}), None);
        assert_eq!(out["status"], "err");
        assert!(
            out["message"]
                .as_str()
                .unwrap()
                .starts_with("the settings at \"/greeting/word\" do not fit step greet: "),
            "{out}"
        );
        let out = step("fallback", json!({}), Some(settings), Value::Null, None);
        assert_eq!(out["status"], "ok");
        assert_eq!(out["done"]["greeting"], "Hello!");
    }

    #[test]
    fn manifest_is_embedded() {
        assert!(MANIFEST.contains("\"name\": \"example-workflow\""));
    }

    /// The package's files, `workflow.json` and what it links to.
    mod package {
        use std::path::Path;

        use mesher_manifest::package::{
            NoCatalog, PackageRule, PackageViolation, WorkflowPackage, validate_package,
        };
        use mesher_manifest::workflow::settings_violations;
        use mesher_manifest::{McpDef, McpRevision, SchemaError, SchemaValidator};
        use serde_json::{Value, json};

        use super::super::MANIFEST;
        use super::step;

        /// JSON Schema 2020-12, with formats, as mesher checks schemas. The
        /// vendored manifest and MCP schemas live in mesher: the build's
        /// `manifest!` runs the manifest rules without them too.
        struct Schemas;

        fn options() -> jsonschema::ValidationOptions<'static> {
            jsonschema::options()
                .with_draft(jsonschema::Draft::Draft202012)
                .should_validate_formats(true)
        }

        fn schema_error(err: &jsonschema::ValidationError<'_>) -> SchemaError {
            SchemaError {
                path: err.instance_path().as_str().to_owned(),
                message: err.to_string(),
            }
        }

        impl SchemaValidator for Schemas {
            fn validate_manifest(&self, _: &Value) -> Vec<SchemaError> {
                Vec::new()
            }

            fn validate_mcp(&self, _: McpRevision, _: McpDef, _: &Value) -> Vec<SchemaError> {
                Vec::new()
            }

            fn compile(&self, schema: &Value) -> Vec<SchemaError> {
                match options().build(schema) {
                    Ok(_) => Vec::new(),
                    Err(err) => vec![schema_error(&err)],
                }
            }

            fn validate_instance(&self, schema: &Value, instance: &Value) -> Vec<SchemaError> {
                match options().build(schema) {
                    Ok(validator) => validator
                        .iter_errors(instance)
                        .map(|err| schema_error(&err))
                        .collect(),
                    Err(err) => vec![schema_error(&err)],
                }
            }
        }

        /// The file at `path`, relative to the crate (and `workflow.json`).
        fn file(path: &str) -> Option<Vec<u8>> {
            std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).ok()
        }

        fn json_file(path: &str) -> Value {
            serde_json::from_slice(&file(path).unwrap()).unwrap()
        }

        fn violations(package: &Value) -> Vec<PackageViolation> {
            validate_package(package, &file, &Schemas, &NoCatalog)
        }

        fn codes(package: &Value) -> Vec<&'static str> {
            violations(package)
                .iter()
                .map(|violation| violation.rule.code())
                .collect()
        }

        #[test]
        fn the_test_validator_refuses_a_broken_schema() {
            let broken = json!({"type": 5});
            assert_eq!(Schemas.compile(&broken).len(), 1);
            assert_eq!(Schemas.validate_instance(&broken, &json!({})).len(), 1);
            let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
            assert_eq!(Schemas.validate_manifest(&manifest), Vec::new());
            assert_eq!(
                Schemas.validate_mcp(McpRevision::ALL[0], McpDef::Tool, &manifest),
                Vec::new()
            );
        }

        /// The catalog's own bar, beyond what an import needs: a data: icon
        /// and instructions for the model (scripts/check-catalog.mjs runs
        /// the catalog builder itself).
        #[test]
        fn the_manifest_has_what_the_catalog_lists_by() {
            let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
            let icon = manifest["icons"][0]["src"].as_str().unwrap();
            assert!(
                icon.starts_with("data:image/svg+xml;base64,")
                    || icon.starts_with("data:image/png;base64,"),
                "{icon}"
            );
            let instructions = manifest["instructions"].as_str().unwrap();
            assert!(instructions.contains("startRun"), "{instructions}");
            assert!(instructions.contains("getRun"), "{instructions}");
        }

        #[test]
        fn the_package_is_valid() {
            let found = violations(&json_file("workflow.json"));
            assert!(found.is_empty(), "{found:#?}");
        }

        #[test]
        fn the_package_links_this_crates_manifest() {
            let package = WorkflowPackage::from_json(&json_file("workflow.json")).unwrap();
            let linked = String::from_utf8(file(&package.manifest).unwrap()).unwrap();
            assert_eq!(linked, MANIFEST);
            let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
            assert_eq!(package.name, manifest["name"]);
            assert_eq!(package.group, manifest["group"]);
            assert_eq!(package.category, manifest["category"]);
            assert_eq!(package.examples.len(), 1);
            assert_eq!(package.schedules.len(), 1);
        }

        #[test]
        fn the_settings_schema_holds_no_secrets_and_compiles() {
            let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
            let schema = &manifest["workflow"]["settings"];
            assert!(schema.is_object());
            assert_eq!(settings_violations(schema), Vec::new());
            assert_eq!(Schemas.compile(schema), Vec::new());
        }

        #[test]
        fn the_settings_example_fits_the_schema_and_the_steps() {
            let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
            let schema = &manifest["workflow"]["settings"];
            let example = json_file("workflow.json")["settingsExample"].clone();
            assert_eq!(Schemas.validate_instance(schema, &example), Vec::new());
            let out = step(
                "greet",
                json!({}),
                Some(example.clone()),
                json!({"iso": "t"}),
                None,
            );
            assert_eq!(out["done"]["greeting"], "Merhaba! It is t.");
            let out = step("fetch", json!({}), Some(example), Value::Null, None);
            assert_eq!(out["calls"][0]["input"]["timeZone"], "Europe/Istanbul");

            // The validator sees through a bad example, and a secret.
            let mut package = json_file("workflow.json");
            package["settingsExample"] = json!({"greeting": {"word": ""}});
            assert_eq!(codes(&package), ["package-settings-example"]);
            let mut leaky = manifest.clone();
            leaky["workflow"]["settings"]["properties"]["apiKey"] = json!({"type": "string"});
            assert!(!settings_violations(&leaky["workflow"]["settings"]).is_empty());
        }

        #[test]
        fn every_example_input_runs() {
            let package = WorkflowPackage::from_json(&json_file("workflow.json")).unwrap();
            assert!(!package.examples.is_empty());
            for example in &package.examples {
                let input = json_file(&example.input);
                let out = step("fetch", input.clone(), Some(json!({})), Value::Null, None);
                assert_eq!(out["status"], "ok", "{}: {out}", example.title);
                assert_eq!(out["calls"][0]["input"]["timeZone"], input["timeZone"]);
            }
            // An input the manifest's schema refuses is caught.
            let mut package = json_file("workflow.json");
            package["examples"][0]["input"] = json!("manifest.json");
            assert_eq!(codes(&package), ["package-example-input"]);
        }

        #[test]
        fn every_schedule_input_runs() {
            let package = WorkflowPackage::from_json(&json_file("workflow.json")).unwrap();
            for schedule in &package.schedules {
                let input = schedule.input.clone().unwrap_or_else(|| json!({}));
                let out = step(
                    "fetch",
                    input,
                    Some(json!({"timeZone": "UTC"})),
                    Value::Null,
                    None,
                );
                assert_eq!(out["status"], "ok", "{}: {out}", schedule.title);
            }
        }

        #[test]
        fn the_validator_catches_a_broken_package() {
            let mut package = json_file("workflow.json");
            package["name"] = json!("another-workflow");
            package["readme"] = json!("../README.md");
            package["icon"] = json!("icon.gif");
            package["schedules"][0]["schedule"] = json!("every morning");
            package["connectors"] = json!([
                {"name": "time", "repo": "meshersh/mesher-connectors", "why": "Tells the time"},
                {"name": "time", "repo": "meshersh/mesher-connectors", "why": "Twice"}
            ]);
            let found = codes(&package);
            for code in [
                "package-name",
                "package-path",
                "package-icon",
                "package-cron",
                "package-connector",
            ] {
                assert!(found.contains(&code), "{code} not in {found:?}");
            }
            assert!(
                violations(&package)
                    .iter()
                    .all(|violation| violation.rule != PackageRule::Shape)
            );
        }

        #[test]
        fn a_used_connector_must_be_listed() {
            // A manifest that uses a connector the package does not list.
            let mut manifest: Value = serde_json::from_str(MANIFEST).unwrap();
            manifest["workflow"]["uses"] = json!(["time", "discord"]);
            let manifest = manifest.to_string().into_bytes();
            let files = |path: &str| {
                if path == "manifest.json" {
                    Some(manifest.clone())
                } else {
                    file(path)
                }
            };
            let found = validate_package(&json_file("workflow.json"), &files, &Schemas, &NoCatalog);
            let codes: Vec<_> = found
                .iter()
                .map(|violation| violation.rule.code())
                .collect();
            assert_eq!(codes, ["package-uses"]);
        }
    }
}
