//! Synthetic consumer boundary for Zed graph materialization.
//! This is not a resolver, signature verifier or production admission API.
//! The expected graph/lock/artifact facts MUST originate from a separately
//! authenticated, complete Zed resolution. The test harness supplies them.
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct PackageId {
    registry: &'static str,
    org: &'static str,
    name: &'static str,
    version: &'static str,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Edge {
    from: PackageId,
    to: PackageId,
    kind: &'static str,
}

#[derive(Clone)]
struct Resolution {
    lock: String,
    graph: String,
    target: &'static str,
    complete: bool,
    roots: Vec<PackageId>,
    nodes: Vec<(PackageId, String)>,
    edges: Vec<Edge>,
}

#[derive(Debug, Eq, PartialEq)]
enum Error {
    Context,
    Duplicate,
    Graph,
    Materialization,
}

fn sha(bytes: &[u8]) -> String {
    format!("sha256:{:x}", Sha256::digest(bytes))
}

fn preflight(
    expected: &Resolution,
    offered: &Resolution,
    lock_bytes: &[u8],
    materialized: &BTreeMap<PackageId, Vec<u8>>,
) -> Result<(), Error> {
    // Expected is a trusted input in the model only, not parsed from an
    // unauthenticated receipt. An offered completeness bit is not authority.
    if !expected.complete
        || !offered.complete
        || expected.lock != offered.lock
        || expected.lock != sha(lock_bytes)
        || expected.graph != offered.graph
        || expected.target != offered.target
    {
        return Err(Error::Context);
    }
    let roots = offered.roots.iter().collect::<BTreeSet<_>>();
    let nodes = offered.nodes.iter().map(|(id, hash)| (id, hash)).collect::<BTreeMap<_, _>>();
    let edges = offered.edges.iter().collect::<BTreeSet<_>>();
    if roots.len() != offered.roots.len()
        || nodes.len() != offered.nodes.len()
        || edges.len() != offered.edges.len()
    {
        return Err(Error::Duplicate);
    }
    let expected_roots = expected.roots.iter().collect::<BTreeSet<_>>();
    let expected_nodes = expected.nodes.iter().map(|(id, hash)| (id, hash)).collect::<BTreeMap<_, _>>();
    let expected_edges = expected.edges.iter().collect::<BTreeSet<_>>();
    if expected_roots.len() != expected.roots.len()
        || expected_nodes.len() != expected.nodes.len()
        || expected_edges.len() != expected.edges.len()
    {
        return Err(Error::Duplicate);
    }
    if roots != expected_roots || nodes != expected_nodes || edges != expected_edges {
        return Err(Error::Graph);
    }
    if roots.iter().any(|id| !nodes.contains_key(*id))
        || edges.iter().any(|edge| !nodes.contains_key(&edge.from) || !nodes.contains_key(&edge.to))
    {
        return Err(Error::Graph);
    }
    let mut reachable = roots;
    loop {
        let old_len = reachable.len();
        for edge in &edges {
            if reachable.contains(&edge.from) {
                reachable.insert(&edge.to);
            }
        }
        if old_len == reachable.len() {
            break;
        }
    }
    if reachable.len() != nodes.len() {
        return Err(Error::Graph);
    }
    if materialized.len() != nodes.len() {
        return Err(Error::Materialization);
    }
    for (id, digest) in nodes {
        let bytes = materialized.get(id).ok_or(Error::Materialization)?;
        if sha(bytes) != *digest {
            return Err(Error::Materialization);
        }
    }
    Ok(())
}

fn id(name: &'static str) -> PackageId {
    PackageId { registry: "registry-a", org: "demo", name, version: "1.0.0" }
}

fn fixture() -> (Resolution, BTreeMap<PackageId, Vec<u8>>) {
    let a = id("app");
    let b = id("lib");
    let c = id("transitive");
    let artifacts = BTreeMap::from([
        (a.clone(), b"app package".to_vec()),
        (b.clone(), b"lib package".to_vec()),
        (c.clone(), b"transitive package".to_vec()),
    ]);
    let resolution = Resolution {
        lock: sha(b"synthetic lock"),
        graph: sha(b"synthetic graph identity"),
        target: "aarch64-linux",
        complete: true,
        roots: vec![a.clone()],
        nodes: artifacts.iter().map(|(id, bytes)| (id.clone(), sha(bytes))).collect(),
        edges: vec![
            Edge { from: a, to: b.clone(), kind: "runtime" },
            Edge { from: b, to: c, kind: "build" },
        ],
    };
    (resolution, artifacts)
}

#[test]
fn exact_closure_and_permutations() {
    let (expected, bytes) = fixture();
    let mut offered = expected.clone();
    offered.nodes.reverse();
    offered.edges.reverse();
    assert_eq!(preflight(&expected, &offered, b"synthetic lock", &bytes), Ok(()));
}

#[test]
fn omitted_transitive_edge_rejects_even_with_complete_claim() {
    let (expected, bytes) = fixture();
    let mut offered = expected.clone();
    offered.edges.pop();
    assert_eq!(preflight(&expected, &offered, b"synthetic lock", &bytes), Err(Error::Graph));
}

#[test]
fn lock_target_projection_and_duplicates_reject() {
    let (expected, bytes) = fixture();
    assert_eq!(preflight(&expected, &expected, b"changed lock", &bytes), Err(Error::Context));
    let mut offered = expected.clone();
    offered.complete = false;
    assert_eq!(preflight(&expected, &offered, b"synthetic lock", &bytes), Err(Error::Context));
    let mut offered = expected.clone();
    offered.target = "wasm32";
    assert_eq!(preflight(&expected, &offered, b"synthetic lock", &bytes), Err(Error::Context));
    let mut offered = expected.clone();
    offered.nodes.push(offered.nodes[0].clone());
    assert_eq!(preflight(&expected, &offered, b"synthetic lock", &bytes), Err(Error::Duplicate));
}

#[test]
fn missing_changed_and_unexpected_artifact_reject() {
    let (expected, mut bytes) = fixture();
    bytes.remove(&id("transitive"));
    assert_eq!(preflight(&expected, &expected, b"synthetic lock", &bytes), Err(Error::Materialization));
    bytes.insert(id("transitive"), b"different bytes".to_vec());
    assert_eq!(preflight(&expected, &expected, b"synthetic lock", &bytes), Err(Error::Materialization));
    let (_, mut bytes) = fixture();
    bytes.insert(id("unexpected"), vec![]);
    assert_eq!(preflight(&expected, &expected, b"synthetic lock", &bytes), Err(Error::Materialization));
}

#[test]
fn structurally_inconsistent_expected_graph_rejects_too() {
    let (mut expected, bytes) = fixture();
    expected.edges.pop();
    assert_eq!(preflight(&expected, &expected, b"synthetic lock", &bytes), Err(Error::Graph));
}
