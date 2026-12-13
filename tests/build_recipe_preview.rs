//! Host-only draft reference; intentionally not wired to the public CLI.
//! Uses existing locked serde/sha2 dependencies; no network or filesystem effects.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const DOMAIN: &[u8] = b"atto/build-recipe/v1\0";
const MAX_BYTES: usize = 1024 * 1024;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Input {
    recipe: String,
    output: String,
    digest: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    schema: String,
    unit: String,
    source: String,
    lock: String,
    closure: String,
    compiler: String,
    toolchain: String,
    runtime: String,
    environment: String,
    policy: String,
    execution_target: String,
    target: String,
    edition: String,
    flags: Vec<String>,
    inputs: Vec<Input>,
    outputs: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum Error {
    Size,
    Shape,
    Identity,
    DuplicateOutput,
    InvalidReference,
}

fn digest(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|v| {
        v.len() == 64 && v.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn identifier(s: &str) -> bool {
    let mut chars = s.bytes();
    s.len() <= 128
        && chars.next().is_some_and(|b| b.is_ascii_lowercase())
        && chars.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
}

fn bounded_string(s: &str) -> bool {
    let n = s.chars().count();
    (1..=1024).contains(&n)
}

fn parse(bytes: &[u8]) -> Result<Recipe, Error> {
    if bytes.len() > MAX_BYTES { return Err(Error::Size); }
    // Typed deserialization rejects duplicate known fields before any map loses them.
    let r: Recipe = serde_json::from_slice(bytes).map_err(|_| Error::Shape)?;
    if r.schema != "atto/build-recipe/v1" || !identifier(&r.unit)
        || ![&r.source, &r.lock, &r.closure, &r.compiler, &r.toolchain, &r.runtime,
            &r.environment, &r.policy].iter().all(|s| digest(s))
        || ![&r.execution_target, &r.target, &r.edition].iter().all(|s| bounded_string(s))
        || r.flags.len() > 4096 || !r.flags.iter().all(|s| bounded_string(s))
        || r.inputs.len() > 4096 || r.outputs.is_empty() || r.outputs.len() > 256
        || !r.outputs.iter().all(|s| identifier(s)) {
        return Err(Error::Identity);
    }
    if r.outputs.iter().collect::<BTreeSet<_>>().len() != r.outputs.len() {
        return Err(Error::DuplicateOutput);
    }
    if !r.inputs.iter().all(|i| digest(&i.recipe) && digest(&i.digest) && identifier(&i.output)) {
        return Err(Error::InvalidReference);
    }
    Ok(r)
}

// This recipe shape has fixed ASCII object keys, strings and arrays only.
// Sorting those keys is equivalent to RFC 8785 UTF-16 key order. No generic
// JCS number handling or arbitrary object keys are claimed.
fn canonical(v: &Value, out: &mut String) -> Result<(), Error> {
    match v {
        Value::String(s) => out.push_str(&serde_json::to_string(s).map_err(|_| Error::Shape)?),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i != 0 { out.push(','); }
                canonical(item, out)?;
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut keys: Vec<_> = map.keys().collect();
            keys.sort_unstable();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i != 0 { out.push(','); }
                out.push_str(&serde_json::to_string(key).map_err(|_| Error::Shape)?);
                out.push(':');
                canonical(map.get(key).ok_or(Error::Shape)?, out)?;
            }
            out.push('}');
        }
        _ => return Err(Error::Shape),
    }
    Ok(())
}

fn recipe_id(bytes: &[u8]) -> Result<String, Error> {
    let recipe = parse(bytes)?;
    let value = serde_json::to_value(recipe).map_err(|_| Error::Shape)?;
    let mut canonical_bytes = String::new();
    canonical(&value, &mut canonical_bytes)?;
    let mut hash = Sha256::new();
    hash.update(DOMAIN);
    hash.update(canonical_bytes.as_bytes());
    Ok(format!("{:x}", hash.finalize()))
}

// Frozen synthetic fixtures from atto-common-source#368, commit
// d1d2945464783f9e32f22fe3d7f9753fb61af536. Replace with reviewed shared
// fixture delivery before production integration.
fn vectors() -> Value {
    serde_json::from_str(include_str!("fixtures/build_recipe_draft_v1.json")).unwrap()
}

fn base() -> Value { vectors()["cases"][0]["recipe"].clone() }
fn encode(v: &Value) -> Vec<u8> { serde_json::to_vec(v).unwrap() }

#[test]
fn shared_vectors_and_key_permutation() {
    for case in vectors()["cases"].as_array().unwrap() {
        let recipe = &case["recipe"];
        let expected = case["expected_sha256"].as_str().unwrap();
        assert_eq!(recipe_id(&encode(recipe)).unwrap(), expected);
        let fields: Vec<_> = recipe.as_object().unwrap().iter().rev().map(|(k, v)| {
            format!("{}:{}", serde_json::to_string(k).unwrap(), v)
        }).collect();
        let reversed = format!("{{ {} }}", fields.join(", "));
        assert_eq!(recipe_id(reversed.as_bytes()).unwrap(), expected);
    }
}

#[test]
fn every_digest_and_target_changes_identity() {
    let original = recipe_id(&encode(&base())).unwrap();
    for key in ["source", "lock", "closure", "compiler", "toolchain", "runtime", "environment", "policy"] {
        let mut r = base();
        r[key] = Value::String(format!("sha256:{}", "a".repeat(64)));
        assert_ne!(recipe_id(&encode(&r)).unwrap(), original, "{key}");
    }
    for key in ["execution_target", "target", "edition"] {
        let mut r = base();
        r[key] = Value::String("different".into());
        assert_ne!(recipe_id(&encode(&r)).unwrap(), original, "{key}");
    }
}

#[test]
fn duplicate_unknown_and_missing_fields_reject() {
    let raw = serde_json::to_string(&base()).unwrap();
    let duplicate = format!("{{\"unit\":\"app\",{}", &raw[1..]);
    assert_eq!(recipe_id(duplicate.as_bytes()), Err(Error::Shape));
    let mut r = base();
    r["unexpected"] = Value::Bool(true);
    assert_eq!(recipe_id(&encode(&r)), Err(Error::Shape));
    let mut r = base();
    r.as_object_mut().unwrap().remove("closure");
    assert_eq!(recipe_id(&encode(&r)), Err(Error::Shape));
}

#[test]
fn malformed_and_duplicate_outputs_reject() {
    let mut r = base();
    r["outputs"] = serde_json::json!(["binary", "binary"]);
    assert_eq!(recipe_id(&encode(&r)), Err(Error::DuplicateOutput));
    r["outputs"] = serde_json::json!(["../binary"]);
    assert_eq!(recipe_id(&encode(&r)), Err(Error::Identity));
    let mut r = base();
    r["inputs"] = serde_json::json!([{"recipe":"bad","output":"binary","digest":"bad"}]);
    assert_eq!(recipe_id(&encode(&r)), Err(Error::InvalidReference));
    let mut r = base();
    r["closure"] = Value::String("sha256:BAD".into());
    assert_eq!(recipe_id(&encode(&r)), Err(Error::Identity));
}

#[test]
fn bounds_and_ordered_fields() {
    assert_eq!(recipe_id(&vec![b' '; MAX_BYTES + 1]), Err(Error::Size));
    let mut r = base();
    r["flags"] = serde_json::json!(vec!["x"; 4097]);
    assert_eq!(recipe_id(&encode(&r)), Err(Error::Identity));
    let mut r = base();
    r["outputs"] = serde_json::json!(["debug", "binary"]);
    assert_ne!(recipe_id(&encode(&r)).unwrap(), recipe_id(&encode(&base())).unwrap());
}
