use mesher_hook_sdk::{Request, hmac_sha256_hex};
use serde_json::{Map, Value, json};

use super::*;

const SECRET: &str = "s3cret";

/// A request with `body`, signed with `SECRET`, for a registration
/// watching `environments`.
fn request(body: &Value, environments: &[&str]) -> HandleInput {
    let body = body.to_string();
    let signature = format!(
        "sha256={}",
        hmac_sha256_hex(SECRET.as_bytes(), body.as_bytes())
    );
    let mut inputs = Map::new();
    inputs.insert("webhookSecret".into(), json!(SECRET));
    inputs.insert("environments".into(), json!(environments));
    HandleInput {
        abi_version: 1,
        registration_id: "r1".into(),
        request: Request {
            method: "POST".into(),
            path: "/".into(),
            headers: [(SIGNATURE.to_owned(), vec![signature])].into(),
            body: body.into_bytes(),
            ..Request::default()
        },
        inputs,
        now: String::new(),
    }
}

fn deploy(status: &str) -> Value {
    json!({
        "id": "d-42", "status": status, "service": "api",
        "environment": "production", "url": "https://deploys.example.com/d-42"
    })
}

#[test]
fn the_manifest_declares_a_required_secret_and_every_event() {
    let manifest = manifest();
    assert_eq!(manifest.name, "my-hook");
    assert!(manifest.icon.starts_with("data:image/svg+xml;base64,"));
    assert!(manifest.inputs[0].secret && manifest.inputs[0].required);
    let events: Vec<&str> = manifest.events.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(events, ["deploy.succeeded", "deploy.failed"]);
}

#[test]
fn a_deploy_becomes_its_event() {
    let output = handle(&request(&deploy("failed"), &[]));
    assert!(output.accept);
    let event = &output.events[0];
    assert_eq!(event.name, "deploy.failed");
    assert_eq!(event.dedup_key, "d-42");
    assert_eq!(event.subject, "api failed to deploy to production");
    // The payload is the body as the service sent it.
    assert_eq!(event.payload, deploy("failed"));

    let output = handle(&request(&deploy("succeeded"), &["staging", "production"]));
    assert_eq!(output.events[0].name, "deploy.succeeded");
    assert_eq!(output.events[0].subject, "api deployed to production");
}

#[test]
fn what_is_not_watched_fires_nothing() {
    assert_eq!(
        handle(&request(&deploy("succeeded"), &["staging"])),
        Output::ignore("production is not watched")
    );
    assert_eq!(
        handle(&request(&deploy("started"), &[])),
        Output::ignore("a deploy that is started")
    );
}

#[test]
fn a_wrong_signature_or_body_is_refused() {
    let mut input = request(&deploy("failed"), &[]);
    input.request.body = b"{}".to_vec();
    assert!(
        !handle(&input).accept,
        "a body that does not match its signature"
    );
    let mut input = request(&deploy("failed"), &[]);
    input.request.headers.clear();
    assert!(!handle(&input).accept, "no signature");
    let mut input = request(&deploy("failed"), &[]);
    input.inputs.insert("webhookSecret".into(), json!("other"));
    assert!(!handle(&input).accept, "another secret");
    assert_eq!(
        handle(&request(&json!({ "id": 1 }), &[])),
        Output::reject("the body is not a deploy")
    );
    // Signed, but not JSON.
    let mut input = request(&json!(null), &[]);
    input.request.body = b"not json".to_vec();
    input.request.headers.insert(
        SIGNATURE.to_owned(),
        vec![format!(
            "sha256={}",
            hmac_sha256_hex(SECRET.as_bytes(), b"not json")
        )],
    );
    assert_eq!(handle(&input), Output::reject("the body is not a deploy"));
}
