//! AttoLang browser compiler: `.atto` source -> WebAssembly, itself built for
//! `wasm32-unknown-unknown` so the playground compiles entirely client-side.
//!
//! Syntax follows `docs/grammar.ebnf` of the Java reference compiler; `int`
//! follows the LLVM backend and spec chapter 17 (signed 64-bit, checked).
//! This is a subset compiler: every construct outside the admitted subset is
//! rejected with a diagnostic and never produces an artifact. See README.md.

pub mod ast;
/// Bounded actor DATA transport codec, not guest lowering.
pub mod actor_adt_data_wire_v1;
/// Serialized validated DATA copy-admission host mailbox.
pub mod actor_adt_mailbox_v1;
/// Bounded typed-IR application DATA effect closure.
pub mod actor_send_effect_graph;
/// Fixed AOT numeric performance probe registry and no-allocation counter reference.
pub mod perf_probe_registry;
/// Candidate HTTP async request/resume ABI; no guest imports until verified lowering.
pub mod browser_http_abi_v1;
/// Versioned actor-owned scalar snapshot codec groundwork, not durable runtime.
pub mod actor_persistence;
/// Bounded 32-bit actor slab heap (Offset32/Handle32), C++/wasm32 parity.
pub mod actor_slab_heap;
/// Trusted synchronized host temporal slab adapter; not guest lowering.
pub mod actor_slab_temporal_heap;
/// Trusted logical host escrow ledger; not guest lowering or physical allocation.
pub mod mailbox_receipt_ledger_v1;
/// Restricted compiler-host identity-aware temporal CFG analysis.
pub mod temporal_identity_plan_v2;
/// Restricted compiler-host temporal CFG analysis, not guest lowering.
pub mod temporal_check_plan_v1;
/// Bounded static synchronous actor call graphs; not continuation lowering.
pub mod actor_stack_bound;
/// Opt-in checked scalar task work bounds, not physical execution time.
pub mod task_turn_bound;
/// Recognize and reject unlowered named collection layouts before Wasm emission.
pub mod collection_layout;
/// Target-ABI-agnostic checked scalar layout planning; no guest allocation.
pub mod collection_layout_plan;
/// Executable Rust storage kernel only; source-compiled guest admission remains gated.
pub mod collection_layout_storage;
pub mod collection_storage_placement;
pub mod collection_owner_arena;
/// Narrow genuine source-compiled scalar collection guest profile; all else fails closed.
pub mod collection_layout_guest;
/// Bounded source-compiled immutable List<int> pattern guest.
pub mod list_pattern_guest;
/// Compile-time typed pattern fragment reference; not general guest lowering.
pub mod sequence_pattern_fragments;
/// Shared canonical generic binding for production and guest collection parsers.
pub mod collection_layout_type;
pub mod channel_width;
/// Pinned canonical typed AOT copy-plan admission (borrow-checker.rs PR #32).
/// Upstream candidate commit 8b4d90f6b31b6c11483b9025a5055d91079ce220.
/// Source Git blob c167fe483abed0d38d5c8a25777e529d705ba48c.
// The canonical verifier is imported byte-identically from the independent
// checker. Do not edit its SHA-pinned body for Clippy-only style changes.
#[allow(clippy::needless_return)]
pub mod copy_graph_v1;
pub mod borrow_export;
pub mod index_export;
pub mod escape_new_site_seed;
mod index_scalar_cfg;
mod gradual_scalar_audit;
pub mod allocation_census;
pub mod loan_binding_census;
/// Bounded compiler-host lifetime region solver; not guest admission.
pub mod lifetime_regions_v1;
/// Fail-closed compiler-core preflight for sealed Future-family ownership.
pub mod core_future_ownership;
pub mod check;
/// Staged typed V2 call planning; not yet connected to executable lowering.
pub mod call_presence_v2;
/// Shape-only callable metadata plan; never authorizes guest lowering.
pub mod callable_metadata_plan_v1;
/// Opt-in literal-only metadata and restricted scalar source lowering.
pub mod callable_metadata_syntax_v1;
pub mod diag;
pub mod lsp_diagnostics;
pub mod generator_cfg;
pub mod generator_frame;
pub mod lexer;
mod js_scalar;
pub mod library;
pub mod io_shorthand;
pub mod detached_io;
pub mod parser;
mod raw_pointer_slot;
mod struct_value_guest;
mod bounded_set_guest;
/// Immutable profile-aware canonical names visible without explicit imports.
pub mod prelude;
/// Source-local scalar generic specialization before typed browser lowering.
pub mod scalar_generic;
mod contextual_ir;
mod contextual_specialization;
/// Closed-world, nonescaping Pointer<int> lexical read loan; general pointers remain gated.
pub mod pointer_local;
/// Checked single-source module functions; external imports remain unlinked.
pub mod module_lower;
/// Bounded host-independent direct relative-file linker.
pub mod const_import_link;
pub mod import_link;
/// Bounded in-memory project compiler transport; no filesystem or network access.
pub mod browser_project_v1;
mod project_body_origin;
pub mod import_v2;
pub mod import_tree;
pub mod static_import_graph;
/// Canonical bounded declaration identity v1 for incremental compiler metadata.
/// This identity is not itself cache admission or artifact reuse authority.
pub mod incremental_declaration_id;
/// Checked physical layout metadata; does not admit guest reference operations.
pub mod ref_layout;
/// Four-byte CONTROL-plane generation12/slot20 codec; not an actor reference or guest heap.
pub mod control_ref32;
// Host-only substrates; no guest ownership or physical layout certification.
pub mod owner_arena;
pub mod actor_arena;
pub mod actor_terminal_drain;
/// Host-only serialized task polling meter; no guest checkpoint lowering.
pub mod host_cooperation_gate;
pub mod actor_placement;
pub mod layout_trace;
pub mod layout_plan;
/// Verified source-graph imports and canonical module identities.
pub mod linked_symbols;
pub mod linker;
pub mod package_resolver;
mod verified_quantities;
mod allocation_guarantees;
pub mod verified_bounds;
mod quantity_scale;
/// Lock-pinned registry namespaces and bounded offline direct-function guest linking.
pub mod registry_namespace;
#[cfg(target_os = "linux")]
mod secure_fs;
pub mod sha256;
/// Canonical cache-key envelope only; no artifact reuse authority.
pub mod compiler_cache_key;
pub mod incremental;
/// Fail-closed monomorphic scalar Any specialization; no dynamic Any ABI.
pub mod any_type_lower;
/// Source-local scalar products use the checked class/constructor guest ABI.
pub mod shape_lower;
/// Identity-free value classes cannot be compiled as identity-bearing browser classes.
pub mod value_class_admission;
/// Checked source-local trait and class composition.
pub mod nominal_lower;
/// Source-located actor/struct conformance admission; never an executable ABI.
pub mod nominal_contract_admission;
/// Checked actor-local interface receiver lowering; never external ActorRef dispatch.
pub mod actor_implements_lower;
/// Explicitly unlinked foreign prototypes and source-only exports.
pub mod visibility_lower;
/// Direct routine-only and statically specialized named callbacks.
pub mod routine_lower;
/// Bounded reference scheduler gate; not yet wired to guest Wasm execution.
pub mod state_admission;
/// Owner-thread-only bounded stdio admission; not a guest transport.
pub mod buffered_stdio;
mod static_stdio_display;
/// Internal resolved-call effect closure; not guest continuation lowering.
pub mod runtime_parking_effects;
pub mod target_syntax;
/// File-scoped namespace headers derived from a package-relative source path.
pub mod namespace;
pub mod tuple_binding_admission;
pub mod tuple_binding_lower;
/// Static, fail-closed typed tuple element loans; no object guest ABI yet.
pub mod tuple_ownership_ir;
/// Bounded scalar slot admission; not yet wired to executable indexing.
pub mod sequence_index_plan;
mod sequence_index_guest;
pub mod target_typed;
/// Restricted lexer-backed actor contract header witness; no execution authority.
pub mod actor_scalar_signature;
/// Isolated coroutine codegen; only the narrow scoped-resource profile is gated in.
pub mod v2;
/// Parse and reject unsupported top-level type declaration contracts before guest emission.
pub mod type_declarations;
pub mod wasm;

pub use diag::{Diagnostic, Pos};

pub const SOURCE_CAP: usize = 64 * 1024;
pub const ABI_VERSION: u32 = 2;
pub const COMPILER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Compile the opt-in owned Future cleanup/recovery continuation profile.
pub fn compile_owned_unwind_v1(source: &str) -> Result<Vec<u8>, Diagnostic> {
    wasm::owned_unwind_v1::compile(source)
}

/// Experimental bounded, synchronous sequence profile with one private Wasm
/// linear-memory slot. No library expansion, generic MIR or exported memory.
pub fn compile_sequence_heap32_v1(source:&str)->Result<Vec<u8>,Diagnostic>{
    if source.len() > SOURCE_CAP || source.starts_with('\u{feff}') || source.contains('\0') {
        return Err(Diagnostic::new(Pos::default(), "E_SEQUENCE_SOURCE", "invalid bounded sequence source"));
    }
    let tokens=lexer::lex(source)?;
    sequence_index_guest::emit_heap32(&tokens)
}

/// Opt-in bounded growable Array guest using private bump storage within one page.
/// Returns status 0, 10 (index), or 12 (budget/reentry). No default ABI change.
pub fn compile_growing_array_heap32_v1(source:&str)->Result<Vec<u8>,Diagnostic>{
    if source.len()>SOURCE_CAP || source.starts_with('\u{feff}') || source.contains('\0'){
        return Err(Diagnostic::new(Pos::default(),"E_SEQUENCE_SOURCE","invalid bounded sequence source"));
    }
    sequence_index_guest::emit_growing_heap32(&lexer::lex(source)?)
}

/// Opt-in bounded guest with one imported fixed page; trusted host owns backing.
pub fn compile_growing_array_host_backed_v1(source:&str)->Result<Vec<u8>,Diagnostic>{
    if source.len()>SOURCE_CAP || source.starts_with('\u{feff}') || source.contains('\0'){
        return Err(Diagnostic::new(Pos::default(),"E_SEQUENCE_SOURCE","invalid bounded sequence source"));
    }
    sequence_index_guest::emit_growing_heap32_with_backing(&lexer::lex(source)?,true)
}

/// Compile a closed scalar task and return an opt-in typed-node work bound.
// Rejects unproven synchronous work; ordinary compile remains unchanged.
pub fn compile_with_task_turn_bound(source:&str)->Result<(Vec<u8>,Vec<task_turn_bound::TurnBound>),Diagnostic>{
    let expanded=library::expand(source)?;
    if expanded!=source||source.len()>SOURCE_CAP{return Err(Diagnostic::new(Pos::default(),"E_TASK_WORK_UNPROVEN","closed source only"));}
    let mut typed=None;
    let bytes=compile_inner_mode(&expanded,None,false,false,Some(&mut typed))?;
    let p=typed.ok_or_else(||Diagnostic::new(Pos::default(),"E_TASK_WORK_UNPROVEN","specialized emission unavailable"))?;
    let bounds=task_turn_bound::from_checked(&p)?;
    Ok((bytes,bounds))
}

/// Opt-in checked scalar root task with one imported fixed 16-page memory.
pub fn compile_host_backed_task_v1(source:&str)->Result<Vec<u8>,Diagnostic>{
    let deny=||Diagnostic::new(Pos::default(),"E_TASK_BACKING_PROFILE","closed bounded scalar root timer task only");
    if source.len()>SOURCE_CAP||source.starts_with('\u{feff}')||source.contains('\0'){return Err(deny());}
    let expanded=library::expand(source)?;
    if expanded!=source{return Err(deny());}
    let mut typed=None;
    let _=compile_inner_mode(&expanded,None,false,false,Some(&mut typed))?;
    let p=typed.ok_or_else(deny)?;
    let bounds=task_turn_bound::from_checked(&p)?;
    if p.tasks.len()!=1||!p.heap||p.strings||!p.data.is_empty()||!p.globals.is_empty()||p.raise_tag||p.catch_depth
        ||bounds.iter().any(|b|b.max_typed_node_visits>1_000_000)
        ||p.tasks.iter().flat_map(|t|&t.steps).any(|s|matches!(s,check::TTaskStep::Suspend(op) if !matches!(op,check::TSuspend::Sleep(_)))){
        return Err(deny());
    }
    let bytes=wasm::emit_host_backed_task(&p);
    if bytes.len()>wasm::MAX_OUTPUT{return Err(deny());}
    Ok(bytes)
}

/// Compile one `.atto` source file to a guest WebAssembly module.
pub fn compile(source: &str) -> Result<Vec<u8>, Diagnostic> {
    let source = library::expand(source)?;
    compile_inner(&source, None)
}

/// Canonical lossless logical unit identity shared by CLI facts, browser facts,
/// and scalar CFG receipts. Transport limits are enforced separately.
pub fn valid_index_unit(unit: &str) -> bool { index_scalar_cfg::valid_unit(unit) }

/// Ordinary closed guest compile plus a bounded projection of its final checked IR.
/// Specialized emission paths that do not reach the capture hook fail closed.
pub fn compile_with_scalar_cfg(source: &str, unit: &str) -> Result<(Vec<u8>, String), Diagnostic> {
    if source.len() > SOURCE_CAP || source.starts_with('\u{feff}') || source.contains('\0') || !valid_index_unit(unit) {
        return Err(index_scalar_cfg::denied("invalid source or logical unit"));
    }
    let expanded = library::expand(source)?;
    if expanded != source { return Err(index_scalar_cfg::denied("library-expanded units require dependency manifests")); }
    let mut typed = None;
    let bytes = compile_inner_mode(&expanded, None, false, false, Some(&mut typed))?;
    let program = typed.ok_or_else(|| index_scalar_cfg::denied("specialized lowering has no CFG receipt"))?;
    let receipt = index_scalar_cfg::emit(&program, source, unit)?;
    Ok((bytes, receipt))
}


/// Opt-in diagnostic only. Uses the same checked guest capture and SSA
/// projection as the existing scalar CFG exporter. Guest bytes are unchanged;
/// neither the returned model results nor this API enable strict admission.
pub fn compile_with_gradual_scalar_audit(source: &str, unit: &str, selected: &str) -> Result<(Vec<u8>, String), Diagnostic> {
    if source.len() > SOURCE_CAP || source.starts_with('\u{feff}') || source.contains('\0') || !valid_index_unit(unit) {
        return Err(index_scalar_cfg::denied("invalid source or logical unit"));
    }
    let expanded = library::expand(source)?;
    if expanded != source { return Err(index_scalar_cfg::denied("library-expanded units require dependency manifests")); }
    let mut typed = None;
    let bytes = compile_inner_mode(&expanded, None, false, false, Some(&mut typed))?;
    let program = typed.ok_or_else(|| index_scalar_cfg::denied("specialized lowering has no CFG receipt"))?;
    let report = index_scalar_cfg::emit_audit(&program, source, unit, selected, &bytes)?;
    Ok((bytes, report))
}

/// Diagnostic census from the same checked program used for ordinary Wasm.
/// Only a closed acyclic straight-line normal-completion profile is admitted.
pub fn compile_with_allocation_census(source:&str)->Result<(Vec<u8>,allocation_census::Census),Diagnostic>{
    let expanded=library::expand(source)?;
    if expanded!=source||source.len()>SOURCE_CAP{return Err(Diagnostic::new(Pos::default(),"E_ALLOC_CENSUS","closed source only"))}
    let mut typed=None;
    let bytes=compile_inner_mode(&expanded,None,false,false,Some(&mut typed))?;
    let p=typed.ok_or_else(||Diagnostic::new(Pos::default(),"E_ALLOC_CENSUS","specialized emission unavailable"))?;
    let census=allocation_census::from_checked(&p)?;
    Ok((bytes,census))
}


/// Diagnostic normal-flow lifetime graph for a closed, nontrapping, single-assignment
/// scalar main, derived from the same checked IR used by ordinary emission.
/// This is not an allocation, ownership, or physical stack certificate.
pub fn compile_with_scalar_frame_events(source: &str) -> Result<(Vec<u8>, check::scalar_frame_events::FrameGraph), Diagnostic> {
    let deny = || Diagnostic::new(Pos::default(), "E_FRAME_EVENTS", "closed scalar frame profile only");
    if source.len() > SOURCE_CAP { return Err(deny()); }
    let expanded = library::expand(source)?;
    if expanded != source { return Err(deny()); }
    let mut typed = None;
    let bytes = compile_inner_mode(&expanded, None, false, false, Some(&mut typed))?;
    let graph = check::scalar_frame_events::derive(&typed.ok_or_else(deny)?)?;
    Ok((bytes, graph))
}

/// Acyclic branching variant of the diagnostic frame graph. All reads
/// are initialized and nontrapping; loops, repeated definitions, ownership
/// and cleanup effects remain outside the supported profile.
pub fn compile_with_scalar_frame_cfg(source: &str) -> Result<(Vec<u8>, check::scalar_frame_events::FrameGraph), Diagnostic> {
    let deny = || Diagnostic::new(Pos::default(), "E_FRAME_EVENTS", "closed scalar frame CFG only");
    if source.len() > SOURCE_CAP { return Err(deny()); }
    let expanded = library::expand(source)?;
    if expanded != source { return Err(deny()); }
    let mut typed = None;
    let bytes = compile_inner_mode(&expanded, None, false, false, Some(&mut typed))?;
    let graph = check::scalar_frame_events::derive_cfg(&typed.ok_or_else(deny)?)?;
    Ok((bytes, graph))
}

/// Bounded cyclic normal-flow scalar diagnostic; no physical storage change.
pub fn compile_with_scalar_loop_frame(source: &str) -> Result<(Vec<u8>, check::scalar_frame_events::FrameGraph), Diagnostic> {
    let deny = || Diagnostic::new(Pos::default(), "E_FRAME_EVENTS", "closed scalar loop CFG only");
    if source.len() > SOURCE_CAP { return Err(deny()); }
    let expanded = library::expand(source)?;
    if expanded != source { return Err(deny()); }
    let mut typed = None;
    let bytes = compile_inner_mode(&expanded, None, false, false, Some(&mut typed))?;
    let graph = check::scalar_frame_events::derive_loop_cfg(&typed.ok_or_else(deny)?)?;
    Ok((bytes, graph))
}

/// Diagnostic checked arithmetic graph with separate success and trap exits.
pub fn compile_with_checked_trap_frame(source: &str) -> Result<(Vec<u8>, check::scalar_frame_events::CheckedTrapGraph), Diagnostic> {
    let deny = || Diagnostic::new(Pos::default(), "E_FRAME_EVENTS", "closed checked scalar trap graph only");
    if source.len() > SOURCE_CAP { return Err(deny()); }
    let expanded = library::expand(source)?;
    if expanded != source { return Err(deny()); }
    let mut typed = None;
    let bytes = compile_inner_mode(&expanded, None, false, false, Some(&mut typed))?;
    let graph = check::scalar_frame_events::derive_checked_trap(&typed.ok_or_else(deny)?)?;
    Ok((bytes, graph))
}

/// Diagnostic provenance for actual checked straight-line main loan bindings.
/// Normal compile semantics and guest bytes are unchanged.
pub fn compile_with_loan_binding_census(source:&str)->Result<(Vec<u8>,Vec<loan_binding_census::Binding>),Diagnostic>{
    let _guard=loan_binding_census::Guard::begin()?;
    let expanded=library::expand(source)?;
    if expanded!=source||source.len()>SOURCE_CAP{return Err(Diagnostic::new(Pos::default(),"E_LOAN_CENSUS","closed source only"))}
    let mut typed=None;
    let bytes=compile_inner_mode(&expanded,None,false,false,Some(&mut typed))?;
    let p=typed.ok_or_else(||Diagnostic::new(Pos::default(),"E_LOAN_CENSUS","specialized emission unavailable"))?;
    let bindings=loan_binding_census::reconcile(&p,_guard.finish()?)?;
    Ok((bytes,bindings))
}

/// Current-main diagnostic export for closed straight-line shared-class loans.
/// This returns the same guest bytes as ordinary compilation. The manifest
/// is not a production safety certificate or a complete program effect census.
pub fn compile_with_shared_class_loan_wire(source:&str)->Result<(Vec<u8>,String),Diagnostic>{
    let _guard=loan_binding_census::Guard::begin()?;
    let expanded=library::expand(source)?;
    if expanded!=source||source.len()>SOURCE_CAP{return Err(Diagnostic::new(Pos::default(),"E_LOAN_CENSUS","closed source only"))}
    let mut typed=None;
    let bytes=compile_inner_mode(&expanded,None,false,false,Some(&mut typed))?;
    let p=typed.ok_or_else(||Diagnostic::new(Pos::default(),"E_LOAN_CENSUS","specialized emission unavailable"))?;
    let bindings=loan_binding_census::reconcile(&p,_guard.finish()?)?;
    let wire=loan_binding_census::export_shared_class_wire(&p,&bindings)?;
    Ok((bytes,wire))
}

/// Opt-in synchronous scalar function-entry coverage. Reuse the ordinary
/// admission/lowering pipeline and select instrumentation at the final typed
/// emission boundary. Specialized emission paths fail closed.
pub fn compile_function_coverage(source: &str) -> Result<Vec<u8>, Diagnostic> {
    let source = library::expand(source)?;
    compile_inner_mode(&source, None, false, true, None)
}

fn coverage_unsupported() -> Diagnostic {
    Diagnostic::new(Pos { line: 1, col: 1 }, "E_COVERAGE_UNSUPPORTED",
        "function coverage is limited to the checked synchronous scalar Wasm profile")
}

/// Compile the checked scalar ESM profile; unsupported IR fails closed.
pub fn compile_js(source: &str) -> Result<String, Diagnostic> {
    let source = library::expand(source)?;
    let bytes = compile_inner_target(&source, None, true)?;
    String::from_utf8(bytes).map_err(|_| js_scalar::unsupported())
}

/// Explicit single-file namespace-v2 entrypoint. File/default/omitted
/// are identical; named/folder membership remains a package-linker concern.
/// Uses the existing checked compiler, never a second guest emitter.
pub fn compile_namespace_file_v2(source: &str) -> Result<Vec<u8>, Diagnostic> {
    let prepared = namespace::prepare_file_v2(source)?;
    let tokens = lexer::lex(&prepared)?;
    reject_unlowered_ensemble_publication(&tokens)?;
    if let Some(completed) = target_syntax::complete_file_classes_v2(&tokens)? {
        return compile_prelexed_target(completed, None, false);
    }
    compile(&prepared)
}

/// Same single-file profile for the existing checked JavaScript emitter.
pub fn compile_js_namespace_file_v2(source: &str) -> Result<String, Diagnostic> {
    let prepared = namespace::prepare_file_v2(source)?;
    let tokens = lexer::lex(&prepared)?;
    reject_unlowered_ensemble_publication(&tokens)?;
    if let Some(completed) = target_syntax::complete_file_classes_v2(&tokens)? {
        return String::from_utf8(compile_prelexed_target(completed, None, true)?)
            .map_err(|_| js_scalar::unsupported());
    }
    compile_js(&prepared)
}

/// Opt-in verified scalar profile. The ordinary compiler and linked-source
/// paths remain unchanged. Strict requests never fall back to ordinary emission.
pub fn compile_verified_strict(source: &str) -> Result<Vec<u8>, Diagnostic> {
    let pos = Pos { line: 1, col: 1 };
    if source.len() > SOURCE_CAP {
        return Err(Diagnostic::new(pos, "E_SOURCE_LIMIT", "source exceeds strict input cap"));
    }
    let tokens = lexer::lex(source)?;
    reject_unlowered_ensemble_publication(&tokens)?;
    if allocation_guarantees::present(&tokens) {
        return Err(Diagnostic::new(pos, "E_VERIFY_UNSUPPORTED", "allocation guarantees use the ordinary checked AOT profile"));
    }
    match verified_quantities::lower_mode(source, &tokens, true)? {
        Some(verified_quantities::Lowered::Typed(program)) => {
            let bytes = wasm::emit_quantity_program(&program);
            if bytes.len() > wasm::MAX_OUTPUT {
                return Err(Diagnostic::new(pos, "E_OUTPUT_LIMIT", "generated module exceeds 1 MiB"));
            }
            Ok(bytes)
        }
        _ => Err(Diagnostic::new(pos, "E_VERIFY_UNSUPPORTED",
            "strict verification currently supports only typed quantity programs")),
    }
}

/// Compile with a caller-supplied logical, package-relative source file path.
/// Required when the source declares `use default namespace[(N)];`.
pub fn compile_with_path(source: &str, logical_path: &std::path::Path)
    -> Result<Vec<u8>, Diagnostic> {
    let source = library::expand(source)?;
    compile_inner(&source, Some(logical_path))
}

/// Compile a project entry with trusted caller-supplied relative source loading.
pub fn compile_with_imports<F>(
    source: &str, logical_path: &std::path::Path, load: F,
) -> Result<Vec<u8>, Diagnostic>
where F: FnMut(&std::path::Path) -> std::io::Result<String> {
    compile_with_import_origin(source, logical_path, load, &mut None)
}

pub(crate) fn compile_with_import_origin<F>(
    source: &str, logical_path: &std::path::Path, mut load: F,
    origin: &mut Option<std::path::PathBuf>,
) -> Result<Vec<u8>, Diagnostic>
where F: FnMut(&std::path::Path) -> std::io::Result<String> {
    *origin = Some(logical_path.to_owned());
    if source.len() > SOURCE_CAP {
        return Err(Diagnostic::new(Pos { line: 1, col: 1 }, "E_SOURCE_LIMIT",
            format!("source exceeds {SOURCE_CAP} UTF-8 bytes")));
    }
    let lexical = lexer::lex(source)?;
    reject_unlowered_ensemble_publication(&lexical)?;
    *origin = None;
    if raw_pointer_slot::present(&lexical) {
        return compile_inner(source, Some(logical_path));
    }
    if allocation_guarantees::present(&lexical) {
        return Err(Diagnostic::new(Pos { line: 1, col: 1 }, "E_ANNOTATION_LINK_UNVERIFIED",
            "annotated linked-source compilation requires a verified cross-file effect contract"));
    }
    // The CLI uses this entry even for files with no imports. Preserve the
    // same closed typed lane as the ordinary browser entry. Its complete
    // source grammar rejects imports before any loader can be invoked.
    // Do not restore the retired closed-expression evaluator.
    if verified_quantities::scalar_contract_header(&lexical) || typed_quantity_header(&lexical) {
        return compile_inner(source, Some(logical_path));
    }
    let mut checked_load = |path: &std::path::Path| -> std::io::Result<String> {
        let loaded = load(path)?;
        if lexer::lex(&loaded).ok().is_some_and(|t| allocation_guarantees::present(&t)) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,
                "annotated dependency requires a verified cross-file effect contract"));
        }
        Ok(loaded)
    };
    let expanded = library::expand_for_file_linker(source)?;
    let unchanged = expanded == source;
    let source = expanded;
    // Bounded relative-file scalar `import const` can substitute only
    // verified literal values, before the existing checker and guest emitter.
    // Full package and environment-backed initialization still fail closed.
    if let Some(tokens) = const_import_link::lower(&source, logical_path, &mut checked_load)? {
        return compile_prelexed(tokens, Some(logical_path));
    }
    let mut return_origins = import_link::ReturnOrigins::new();
    let mut body_origins = project_body_origin::Bodies::new();
    let lowered = import_link::lower_with_origin(&source, logical_path, checked_load, origin, &mut return_origins, &mut body_origins);
    if !unchanged { *origin = None; return_origins.clear(); body_origins.clear(); }
    let tokens = lowered?;
    *origin = None;
    let mut checked_origin = None;
    let result = compile_prelexed_mode(tokens, Some(logical_path), false, false, None, Some((&body_origins, &mut checked_origin)));
    if let (Err(d), Some((name, pos, verified_body))) = (&result, checked_origin) {
        if d.pos == pos {
            if verified_body {
                if let Some((path, _, _)) = body_origins.get(&name) { *origin = Some(path.clone()); }
            } else if d.code == "E_TYPE" {
                if let Some((path, sites)) = return_origins.get(&name) {
                    if sites.contains(&pos) { *origin = Some(path.clone()); }
                }
            }
        }
    }
    result
}

// Select the typed lane for file-leading dimension/unit declarations followed
// by a scalar refinement alias or a standalone public main. Alias-free
// quantities use the same checked IR emitter, never the retired closed-expression
// evaluator. Do not scan function bodies or hijack arbitrary type declarations.
fn typed_quantity_header(tokens: &[lexer::Token]) -> bool {
    use lexer::Tok;
    let word = |i: usize, s: &str| tokens.get(i)
        .is_some_and(|t| matches!(&t.tok, Tok::Ident(n) if n == s));
    let mut i = 0;
    while word(i, "define") && (word(i + 1, "dimension") || word(i + 1, "unit")) {
        i += 2;
        while let Some(t) = tokens.get(i) {
            if t.tok == Tok::Semi { break; }
            if matches!(t.tok, Tok::Eof | Tok::LBrace | Tok::RBrace) { return false; }
            i += 1;
        }
        if !tokens.get(i).is_some_and(|t| t.tok == Tok::Semi) { return false; }
        i += 1;
    }
    if i != 0 && word(i, "pub") && word(i + 1, "fnc") && word(i + 2, "main")
        && tokens.get(i + 3).is_some_and(|t| t.tok == Tok::LParen)
        && tokens.get(i + 4).is_some_and(|t| t.tok == Tok::RParen)
        && tokens.get(i + 5).is_some_and(|t| t.tok == Tok::Arrow)
        && word(i + 6, "int") {
        return true;
    }
    word(i, "type") &&
        tokens.get(i + 1).is_some_and(|t| matches!(&t.tok, Tok::Ident(_))) &&
        tokens.get(i + 2).is_some_and(|t| t.tok == Tok::Assign) &&
        (word(i + 3, "int") || word(i + 3, "i64") || word(i + 3, "i32")) &&
        word(i + 4, "where")
}

// The canonical Ensemble publication fixture is not yet a lowered typed Topic
// call in this compiler. Match real lexer tokens (not comments or strings).
// Do not reserve the ordinary method name try_publish: this narrow candidate
// gate is limited to the share-bang publication shape.
fn reject_unlowered_ensemble_publication(tokens: &[lexer::Token]) -> Result<(), Diagnostic> {
    use lexer::Tok;
    for w in tokens.windows(5) {
        if w[0].tok == Tok::Dot
            && matches!(&w[1].tok, Tok::Ident(name) if name == "try_publish")
            && w[2].tok == Tok::LParen
            && matches!(&w[3].tok, Tok::Ident(name) if name == "share")
            && w[4].tok == Tok::Bang
        {
            return Err(Diagnostic::new(
                w[1].pos,
                "E_ACTOR_PUBSUB_UNSUPPORTED",
                "typed Ensemble Topic.try_publish(share! ...) requires verified guest lowering",
            ));
        }
    }
    Ok(())
}

fn compile_inner(source: &str, logical_path: Option<&std::path::Path>)
    -> Result<Vec<u8>, Diagnostic> {
    compile_inner_target(source, logical_path, false)
}

fn compile_inner_target(source: &str, logical_path: Option<&std::path::Path>, javascript: bool)
    -> Result<Vec<u8>, Diagnostic> {
    compile_inner_mode(source, logical_path, javascript, false, None)
}

fn compile_inner_mode(source: &str, logical_path: Option<&std::path::Path>, javascript: bool, coverage: bool, capture: Option<&mut Option<check::TProgram>>)
    -> Result<Vec<u8>, Diagnostic> {
    if source.len() > SOURCE_CAP {
        return Err(Diagnostic::new(
            Pos { line: 1, col: 1 },
            "E_SOURCE_LIMIT",
            format!("source exceeds {SOURCE_CAP} UTF-8 bytes"),
        ));
    }
    let tokens = lexer::lex(source)?;
    reject_unlowered_ensemble_publication(&tokens)?;
    if coverage && (contextual_specialization::present(&tokens)
        || raw_pointer_slot::present(&tokens)
        || allocation_guarantees::present(&tokens)
        || verified_quantities::scalar_contract_header(&tokens)
        || typed_quantity_header(&tokens)) {
        return Err(coverage_unsupported());
    }
    if contextual_specialization::present(&tokens) {
        return compile_prelexed_target(tokens, logical_path, javascript);
    }
    if raw_pointer_slot::present(&tokens) {
        if javascript { return Err(js_scalar::unsupported()); }
        let lowered = raw_pointer_slot::lower_slot(tokens, source)?;
        return compile_prelexed_target(lowered, logical_path, false);
    }
    if allocation_guarantees::present(&tokens) {
        if javascript { return Err(js_scalar::unsupported()); }
        return allocation_guarantees::compile(tokens);
    }
    // Admit bounded typed quantity/refinement sources and explicitly
    // contracted private scalar headers. The typed lowerer checks the entire
    // file; errors never fall back to the ordinary parser or host evaluation.
    if verified_quantities::scalar_contract_header(&tokens) || typed_quantity_header(&tokens) {
        if javascript { return Err(js_scalar::unsupported()); }
        let pos = tokens[0].pos;
        match verified_quantities::lower(source, &tokens)? {
            Some(verified_quantities::Lowered::Typed(program)) => {
                let bytes = wasm::emit_quantity_program(&program);
                if bytes.len() > wasm::MAX_OUTPUT {
                    return Err(Diagnostic::new(pos, "E_OUTPUT_LIMIT", "generated module exceeds 1 MiB"));
                }
                return Ok(bytes);
            }
            _ => return Err(Diagnostic::new(pos, "E_VERIFY_UNSUPPORTED", "scalar contract did not produce a typed program")),
        }
    }
    compile_prelexed_mode(tokens, logical_path, javascript, coverage, capture, None)
}

/// Never use the recovered v2 backend as a fallback for arbitrary errors.
/// Only a source explicitly requesting a suspending, imported using/timeout
/// profile is eligible. All modern preflight and lowering gates still run.
pub(crate) fn is_scoped_span_guest(tokens: &[lexer::Token]) -> Result<bool, Diagnostic> {
    use lexer::Tok;
    let word = |t: &lexer::Token, name: &str| matches!(&t.tok, Tok::Ident(s) if s == name);
    let at = |i: usize, name: &str| tokens.get(i).is_some_and(|t| word(t,name));
    let ident = |i: usize| match tokens.get(i).map(|t| &t.tok) {
        Some(Tok::Ident(s)) => Some(s.as_str()), _ => None,
    };
    let has_main = tokens.windows(4).any(|w|
        word(&w[0], "pub") && word(&w[1], "suspends")
        && word(&w[2], "fnc") && word(&w[3], "main"));
    let has_package = tokens.windows(2).any(|w| word(&w[0], "from") && word(&w[1], "pkg"));
    let has_timeout = tokens.windows(2).any(|w| word(&w[0], "with") && word(&w[1], "timeout"));
    const BANNED: &[&str] = &[
        "task", "spawn", "actor", "supervisor", "channel", "rx", "Observable",
        "Future", "AsyncGenerator", "ActorRef", "define", "declare", "class",
        "struct", "interface", "trait", "module", "namespace", "new", "yield",
        "try", "catch", "throw", "raise", "panic", "trap", "defer", "recover",
        "select", "readch", "writech", "nb", "cb", "critical", "pipe",
        "export", "external", "internal", "protected",
    ];

    if !has_main || !has_package || !has_timeout || !at(0,"import")
        || !tokens.iter().any(|t| word(t,"using"))
        || !tokens.iter().any(|t| word(t,"await"))
        || tokens.iter().filter(|t| word(t,"fnc")).count()!=1
        || tokens.iter().any(|t| matches!(&t.tok,Tok::Ident(s) if BANNED.contains(&s.as_str())))
    { return Ok(false); }
    // Closed, compiler-owned imports only. Validate the entire leading
    // header before allowing either the library expander or the v2 emitter
    // to select this lane. Optional simple aliases cannot grant any extra
    // runtime export, namespace, filesystem or external-package authority.
    let mut i=0usize;
    let mut kinds=0u8;
    let mut bindings=["span","sleep"];
    let mut names=std::collections::BTreeSet::new();
    for _ in 0..2 {
        if !at(i,"import"){return Ok(false);}
        let pos=tokens[i].pos;
        i+=1;
        let mut selectors=Vec::new();
        loop {
            let Some(export)=ident(i) else{return Ok(false);};
            i+=1;
            let local=if at(i,"as"){
                i+=1;
                let Some(alias)=ident(i) else{return Ok(false);};
                i+=1;
                if parser::is_reserved(alias)||alias.starts_with("__"){
                    return Err(Diagnostic::new(pos,"E_RESERVED","invalid scoped import alias"));
                }
                alias
            }else{export};
            if matches!(local,"stdio"|"time"|"telemetry"|"timeout"|"main")||!names.insert(local){
                return Err(Diagnostic::new(pos,"E_DUPLICATE","conflicting scoped import binding"));
            }
            selectors.push((export,local));
            if selectors.len()>2{return Ok(false);}
            if !matches!(tokens.get(i).map(|t|&t.tok),Some(Tok::Comma)){break;}
            i+=1;
        }
        if !at(i,"from")||!at(i+1,"pkg"){return Ok(false);}
        let Some(Tok::Str(package))=tokens.get(i+2).map(|t|&t.tok) else{return Ok(false);};
        if !matches!(tokens.get(i+3).map(|t|&t.tok),Some(Tok::Semi)){return Ok(false);}
        i+=4;
        for (export,local) in &selectors{
            let kind=match (*export,package.as_str()){
                ("span","core.telemetry")=>1,
                ("sleep","std.time")=>2,
                _=>return Err(Diagnostic::new(pos,"E_MODULE","unknown closed scoped resource export")),
            };
            if kinds&kind!=0{return Err(Diagnostic::new(pos,"E_DUPLICATE","duplicate scoped resource export"));}
            kinds|=kind;
            bindings[if kind==1{0}else{1}]=local;
        }
        // Do not admit grouped or wildcard selectors to execution.
        if selectors.len()!=1{return Ok(false);}
    }
    let Some(body)=tokens.get(i..) else{return Ok(false);};
    // The closed lane admits an alias only when the corresponding resource
    // call is explicitly made through that alias, never via a bare original
    // name resolved by a legacy fallback. Unused aliases are outside this lane.
    for (index, (original,site)) in [("span","using"),("sleep","await")].into_iter().enumerate(){
        let local=bindings[index];
        if local!=original{
            let uses_alias=body.windows(3).any(|w|word(&w[0],site)&&word(&w[1],local)&&w[2].tok==Tok::LParen);
            let uses_old=body.windows(2).any(|w|word(&w[0],original)&&w[1].tok==Tok::LParen);
            if !uses_alias||uses_old{return Err(Diagnostic::new(tokens[0].pos,"E_UNBOUND","scoped import alias must be used at its resource call"));}
        }
    }
    Ok(kinds==3 && at(i,"pub")&&at(i+1,"suspends")&&at(i+2,"fnc")&&at(i+3,"main")
        && !body.iter().any(|t|word(t,"import")||word(t,"use")))
}

fn compile_prelexed(tokens: Vec<lexer::Token>, logical_path: Option<&std::path::Path>)
    -> Result<Vec<u8>, Diagnostic> {
    compile_prelexed_target(tokens, logical_path, false)
}

fn compile_prelexed_target(tokens: Vec<lexer::Token>, logical_path: Option<&std::path::Path>, javascript: bool)
    -> Result<Vec<u8>, Diagnostic> {
    compile_prelexed_mode(tokens, logical_path, javascript, false, None, None)
}

type ReturnOrigin<'a> = (&'a project_body_origin::Bodies, &'a mut Option<(String, Pos, bool)>);

fn compile_prelexed_mode(tokens: Vec<lexer::Token>, logical_path: Option<&std::path::Path>, javascript: bool, coverage: bool, capture: Option<&mut Option<check::TProgram>>, return_origin: Option<ReturnOrigin<'_>>)
    -> Result<Vec<u8>, Diagnostic> {
    reject_unlowered_ensemble_publication(&tokens)?;
    if contextual_specialization::present(&tokens) {
        let typed = contextual_specialization::checked_program(tokens)?;
        actor_stack_bound::verify(&typed)?;
        if javascript { return js_scalar::emit(&typed).map(String::into_bytes); }
        let bytes = wasm::emit(&typed);
        if bytes.len() > wasm::MAX_OUTPUT {
            return Err(Diagnostic::new(Pos { line: 1, col: 1 }, "E_OUTPUT_LIMIT", "generated module exceeds 1 MiB"));
        }
        return Ok(bytes);
    }
    if raw_pointer_slot::present(&tokens) {
        return Err(Diagnostic::new(Pos { line: 1, col: 1 }, "E_POINTER_SLOT_PROFILE", "reusable slots require the original closed source"));
    }
    if allocation_guarantees::present(&tokens) {
        if javascript { return Err(js_scalar::unsupported()); }
        return allocation_guarantees::compile(tokens);
    }

    let original_tokens = namespace::normalize(&tokens, logical_path)?;
    // Affine Future-family violations are diagnosed before any lowerer/emitter.
    // Valid candidates still fail closed until typed await/actor runtime exists.
    core_future_ownership::preflight(&original_tokens)?;
    // Attached nominal struct syntax has its own target AST. Never route it
    // through identity-bearing class or structural shape lowering. Locate
    // top-level declaration headers using lexer tokens, not source text.
    let mut depth = 0usize;
    let mut pending_struct = None;
    for (i, token) in original_tokens.iter().enumerate() {
        if depth == 0 && (matches!(original_tokens.get(i..i.saturating_add(5)),
            Some([lexer::Token { tok: lexer::Tok::Ident(a), .. },
                  lexer::Token { tok: lexer::Tok::Ident(_), .. },
                  lexer::Token { tok: lexer::Tok::Assign, .. },
                  lexer::Token { tok: lexer::Tok::Ident(b), .. },
                  lexer::Token { tok: lexer::Tok::LBrace, .. }])
                if a == "type" && b == "struct")
            || matches!(original_tokens.get(i..i.saturating_add(4)),
                Some([lexer::Token { tok: lexer::Tok::Ident(a), .. },
                      lexer::Token { tok: lexer::Tok::Ident(b), .. },
                      lexer::Token { tok: lexer::Tok::Ident(_), .. },
                      lexer::Token { tok: lexer::Tok::LBrace, .. }])
                    if a == "define" && b == "struct")) {
            pending_struct = Some(i);
        }
        match &token.tok {
            lexer::Tok::LBrace => depth += 1,
            lexer::Tok::RBrace => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    if let Some(start) = pending_struct.take() {
                        if matches!(original_tokens.get(i+1).map(|t| &t.tok),
                            Some(lexer::Tok::Ident(w)) if w == "with") {
                            if start != 0 || !matches!(tokens.first().map(|t| &t.tok),
                                Some(lexer::Tok::Ident(w)) if w == "type" || w == "define") {
                                return Err(Diagnostic::new(original_tokens[start].pos, "E_UNSUPPORTED",
                                    "attached struct execution requires leading file-local declarations"));
                            }
                            let program = struct_value_guest::lower(original_tokens.clone())?;
                            let typed = check::check(&program)?;
                            actor_stack_bound::verify(&typed)?;
                            if typed.heap || typed.strings || !typed.actors.is_empty() {
                                return Err(Diagnostic::new(original_tokens[start].pos, "E_UNSUPPORTED",
                                    "scalar struct lowering must not allocate a class, heap, string or actor"));
                            }
                            if javascript {
                                return js_scalar::emit(&typed).map(String::into_bytes);
                            }
                            if coverage { return Err(coverage_unsupported()); }
                            let bytes = wasm::emit(&typed);
                            if bytes.len() > wasm::MAX_OUTPUT {
                                return Err(Diagnostic::new(original_tokens[start].pos, "E_OUTPUT_LIMIT",
                                    "generated module exceeds 1 MiB"));
                            }
                            return Ok(bytes);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    // A type-declaration syntax preflight must not publish a fake guest artifact.
    if type_declarations::contains_type_declaration(&original_tokens) {
        type_declarations::parse_tokens(&original_tokens)?;
        return Err(Diagnostic::new(original_tokens[0].pos, "E_UNSUPPORTED",
            "type declarations require verified union layout and nominal linking before browser Wasm emission"));
    }
    // Only fully validated actor-local interface methods are attached to
    // an existing actor receive. No generic ActorRef or struct shortcut.
    let source_tokens = if let Some(lowered) =
        actor_implements_lower::lower(&original_tokens)? {
        lowered
    } else {
        nominal_contract_admission::preflight(&original_tokens)?;
        original_tokens
    };
    // Closed scalar sequence source profile; no aggregate identity or escape.
    if let Some(program) = sequence_index_guest::try_lower(&source_tokens)? {
        if coverage { return Err(coverage_unsupported()); }
        if javascript { return Err(js_scalar::unsupported()); }
        if capture.is_some() {
            return Err(Diagnostic::new(source_tokens[0].pos, "E_UNSUPPORTED",
                "bounded sequence compiler facts are not enabled"));
        }
        actor_stack_bound::verify(&program)?;
        let bytes = wasm::emit_checked_range_program(&program);
        if bytes.len() > wasm::MAX_OUTPUT {
            return Err(Diagnostic::new(source_tokens[0].pos, "E_OUTPUT_LIMIT", "generated module exceeds 1 MiB"));
        }
        return Ok(bytes);
    }
    // Bounded, source-compiled scalar layout specialization: complete grammar
    // and checked nominal field offsets are required before any Wasm bytes.
    if let Some(program) = collection_layout_guest::try_lower(&source_tokens)? {
        if coverage { return Err(coverage_unsupported()); }
        if javascript { return Err(js_scalar::unsupported()); }
        actor_stack_bound::verify(&program)?;
        let bytes = wasm::emit(&program);
        if bytes.len() > wasm::MAX_OUTPUT {
            return Err(Diagnostic::new(Pos { line: 1, col: 1 },
                "E_OUTPUT_LIMIT", "generated module exceeds 1 MiB"));
        }
        return Ok(bytes);
    }
    // Bounded List matching uses checked typed heap IR, not an alternate emitter.
    if let Some(program) = list_pattern_guest::try_lower(&source_tokens)? {
        if coverage { return Err(coverage_unsupported()); }
        if javascript { return Err(js_scalar::unsupported()); }
        actor_stack_bound::verify(&program)?;
        let bytes = wasm::emit(&program);
        if bytes.len() > wasm::MAX_OUTPUT {
            return Err(Diagnostic::new(Pos { line: 1, col: 1 },
                "E_OUTPUT_LIMIT", "generated module exceeds 1 MiB"));
        }
        return Ok(bytes);
    }
    // Nested generic Array graphs require a distinct owned allocation, indexing
    // and deep-copy ABI. Never misclassify their missing runtime as malformed
    // named layout syntax, or silently reinterpret copy!! graph requirements.
    for tokens in source_tokens.windows(4) {
        if matches!(
            (&tokens[0].tok, &tokens[1].tok, &tokens[2].tok, &tokens[3].tok),
            (lexer::Tok::Ident(outer), lexer::Tok::Lt,
             lexer::Tok::Ident(inner), lexer::Tok::Lt)
                if outer == "Array" && inner == "Array"
        ) {
            return Err(Diagnostic::new(tokens[0].pos, "E_UNSUPPORTED_TYPE",
                "nested Array<T> requires verified owned allocation, indexing and copy!! graph lowering"));
        }
    }
    // Nominal Array generic syntax goes through the production AST/checker.
    // General-purpose allocation remains fail-closed until fully checked.
    if source_tokens.windows(2).any(|pair| matches!(
        (&pair[0].tok, &pair[1].tok),
        (lexer::Tok::Ident(name), lexer::Tok::Lt) if name == "Array"
    )) {
        // Tuple destructuring owns its element-annotation diagnostics.
        // Parse its header before the general Array<T> probe attempts to
        // interpret an incomplete tuple declaration as a normal statement.
        // In particular, let (a: Array<int>, b) must fail as an unsupported
        // tuple-element type, not a misleading generic E_SYNTAX.
        let _ = tuple_binding_admission::inspect(&source_tokens)?;
        let mut parser = parser::Parser::new(source_tokens.clone());
        let parsed = parser.parse_program()?;
        if parsed.array_types.is_empty() {
            return Err(Diagnostic::new(Pos { line: 1, col: 1 },
                "E_UNSUPPORTED", "Array generic source has no validated collection type"));
        }
        let _ = check::check(&parsed)?;
        return Err(Diagnostic::new(Pos { line: 1, col: 1 },
            "E_UNSUPPORTED", "general-purpose collection execution is not enabled"));
    }
    // A nominal struct is a value; never accidentally dispatch a new
    // out-of-line struct receiver through shape_lower's identity-bearing
    // scalar-class preview ABI. Gate it until a true value ABI is verified.
    let mut structs = Vec::new();
    for w in source_tokens.windows(3) {
        if let [lexer::Token { tok: lexer::Tok::Ident(verb), .. },
                lexer::Token { tok: lexer::Tok::Ident(kind), .. },
                lexer::Token { tok: lexer::Tok::Ident(name), .. }] = w {
            if (verb == "define" || verb == "declare") && kind == "struct" {
                structs.push(name.as_str());
            }
        }
    }
    for (i, tok) in source_tokens.iter().enumerate() {
        if !matches!(&tok.tok, lexer::Tok::Ident(word) if word == "mtd" || word == "constructor") {
            continue;
        }
        let at = |j: usize| source_tokens.get(j).map(|t| &t.tok);
        let owner = match (at(i+1), at(i+2), at(i+3), at(i+4), at(i+5)) {
            (Some(lexer::Tok::LParen), Some(lexer::Tok::Ident(s)), Some(lexer::Tok::Colon),
                Some(lexer::Tok::Ident(n)), _) if s == "self" => Some(n.as_str()),
            (Some(lexer::Tok::LParen), Some(lexer::Tok::Ident(m)),
                Some(lexer::Tok::Ident(s)), Some(lexer::Tok::Colon),
                Some(lexer::Tok::Ident(n))) if m == "mut" && s == "self" => Some(n.as_str()),
            (Some(lexer::Tok::LParen), Some(lexer::Tok::Ident(n)),
                Some(lexer::Tok::RParen), _, _) => Some(n.as_str()),
            (Some(lexer::Tok::LParen), Some(lexer::Tok::Ident(n)),
                Some(lexer::Tok::Ident(s)), _, _) if s == "self" || s == "_" => Some(n.as_str()),
            _ => None,
        };
        if owner.is_some_and(|name| structs.contains(&name)) {
            return Err(Diagnostic::new(tok.pos, "E_UNSUPPORTED",
                "struct receiver/constructor needs a real value ABI; identity-bearing class fallback is forbidden"));
        }
    }
    // The expanded syntax is recognized before normal lowering so that
    // 'declare class' and out-of-line constructors can attach to a concrete
    // local class. Protected state may be parsed but MUST NOT be translated
    // into unlocked ordinary fields on this backend.
    let has_proposal = source_tokens.windows(2).any(|w|
        matches!((&w[0].tok, &w[1].tok),
            (lexer::Tok::Ident(a), lexer::Tok::Ident(b))
                if a == "declare" && (b == "class" || b == "struct")))
        || source_tokens.windows(4).any(|w|
            matches!((&w[0].tok, &w[1].tok, &w[2].tok, &w[3].tok),
                (lexer::Tok::Ident(a), lexer::Tok::Ident(b),
                 lexer::Tok::Ident(c), lexer::Tok::Ident(d))
                    if a == "define" && b == "state" && c == "on" && d == "class"))
        || source_tokens.windows(5).any(|w|
            matches!((&w[0].tok, &w[1].tok, &w[2].tok, &w[3].tok, &w[4].tok),
                (lexer::Tok::Ident(c), lexer::Tok::LParen, lexer::Tok::Ident(_),
                    lexer::Tok::RParen, lexer::Tok::LParen) if c == "constructor"));
    let source_tokens = if has_proposal {
        let headers = target_syntax::parse_target_declarations(&source_tokens)?;
        target_syntax::lower_class_receivers(&source_tokens, &headers)?
    } else {
        source_tokens
    };
    // Do not silently erase the 'value' modifier and emit identity-bearing objects.
    value_class_admission::preflight(&source_tokens)?;
    // Generic instantiation must precede visibility/export discovery: generated
    // functions are private checked specializations, never ambient exports.
    let source_tokens = scalar_generic::lower(source_tokens)?;
    let mut visibility = visibility_lower::lower(source_tokens)?;
    collection_layout::reject_unlowered(&visibility.tokens)?;
    let lowered_modules = module_lower::lower_with_manifest(visibility.tokens)?;
    let toks = any_type_lower::lower(routine_lower::lower(shape_lower::lower(
        nominal_lower::lower(lowered_modules.tokens)?)?)?)?;
    // Only the checked, bounded Copy-scalar Tuple profile can reach guest
    // lowering. Non-scalar tuple graphs/borrows fail closed before parser.
    let toks = pointer_local::lower(tuple_binding_lower::lower(toks)?)?;
    // Detached tasks require ownership, completion callbacks and supervisor
    // error routing. Parse-check early; NEVER execute them as synchronous I/O.
    if let Some(detached) = detached_io::inspect(&toks)?.first() {
        return Err(Diagnostic::new(detached.pos, "E_UNSUPPORTED",
            "supervised do readch/writech syntax recognized, but detached I/O scheduling and completion callbacks are not implemented"));
    }
    // The browser guest already has a typed stdio.print output import.
    // Permit the exact stdio.out << value statement form to lower through
    // that existing checked path. All other channels, streams, read
    // directions and select registrations fail closed until implemented.
    for io in io_shorthand::inspect(&toks)? {
        if io.source_or_sink == "stdio.out"
            && io.direction == io_shorthand::Direction::Write
            && io.context == io_shorthand::Context::Standalone
            && io.mode == io_shorthand::Mode::Direct
            && !io.read_binder_on_left
        {
            continue;
        }
        return Err(Diagnostic::new(io.pos, "E_UNSUPPORTED",
            "I/O direction shorthand recognized, but this capability is not supported by the browser compiler; only standalone stdio.out writes are executable"));
    }
    // Forward-port admission: the public compiler's current lexer, safety
    // checks, nominal and collection lowerings have already run. Do not
    // reinterpret unrelated legacy errors as executable async code.
    if is_scoped_span_guest(&toks)? {
        if javascript { return Err(js_scalar::unsupported()); }
        if coverage || capture.is_some() { return Err(coverage_unsupported()); }
        let bytes = v2::compile(toks)?;
        if bytes.len() > wasm::MAX_OUTPUT {
            return Err(Diagnostic::new(Pos { line: 1, col: 1 },
                "E_OUTPUT_LIMIT", "generated module exceeds 1 MiB"));
        }
        return Ok(bytes);
    }
    // Detect target declarations at any file-scope position, not only at
    // source byte zero. Ignore comments/strings (the lexer already tokenizes
    // them) and ignore nested brace bodies so a string or local expression
    // cannot accidentally switch the compiler into the target grammar.
    let mut braces = 0usize;
    let mut target = false;
    let mut explicit_target = false;
    for i in 0..toks.len() {
        match &toks[i].tok {
            lexer::Tok::LBrace => braces = braces.saturating_add(1),
            lexer::Tok::RBrace => braces = braces.saturating_sub(1),
            lexer::Tok::Ident(word) if braces == 0 => {
                let next = toks.get(i + 1).map(|token| &token.tok);
                if word == "declare" ||
                    (word == "use" && matches!(next,
                        Some(lexer::Tok::Ident(name)) if name == "namespace")) {
                    explicit_target = true;
                    target = true;
                    break;
                }
                // Inline mtd name(...) is not an external receiver. A bare
                // callable named mtd() can still be ambiguous to this scan.
                if word == "mtd" && matches!(next, Some(lexer::Tok::LParen)) {
                    target = true;
                }
            }
            _ => {}
        }
    }
    // Only ambiguous mtd tokens may use the ordinary parser first.
    // Explicit target declarations retain every existing admission gate.
    let ordinary = if target && !explicit_target {
        parser::Parser::new(toks.clone()).parse_program().ok()
    } else { None };
    let mut program = if let Some(program) = ordinary {
        program
    } else if target {
        let headers = target_syntax::parse_target_declarations(&toks)?;
        if !headers.classes.is_empty() {
            // Out-of-line *immutable class* mtd is executable: translate the
            // receiver headers into equivalent in-class method tokens, then
            // reuse the full production parser, checker and guest Wasm emitter.
            // Namespace, imports, actor receivers and mutable-self are gated
            // inside the lowering helper, never silently compiled as classes.
            let lowered = target_syntax::lower_class_receivers(&toks, &headers)?;
            parser::Parser::new(lowered).parse_program()?
        } else if headers.namespace.is_some()
            && headers.imports.is_empty()
            && headers.actors.is_empty()
            && headers.class_forwards.is_empty()
            && headers.state_owners.is_empty()
            && headers.struct_forwards.is_empty()
            && headers.constructors.is_empty()
            && headers.definitions.is_empty()
            && headers.receivers.is_empty()
            && headers.receiver_sites.is_empty()
        {
            // A source namespace is pure file identity, not an implicit import.
            // The target declaration parser has already validated the header
            // and admitted only directly declared ordinary functions here.
            // Strip only that verified leading header and send the remaining
            // source through the normal compiler, checker and Wasm emitter.
            // This never lowers actor/receiver/runtime capability syntax.
            let end = toks.iter().position(|t| t.tok == lexer::Tok::Semi)
                .ok_or_else(|| Diagnostic::new(toks[0].pos, "E_SYNTAX",
                    "unterminated file namespace"))?;
            parser::Parser::new(toks[end + 1..].to_vec()).parse_program()?
        } else {
            // Actor mtd stays strictly syntax/type preflight only. An ActorRef
            // must never acquire unverified synchronous method dispatch.
            let typed = target_typed::lower_target_signatures(&headers)?;
            let actor_ast = target_typed::build_actor_program(&headers, &typed);
            check::check_target_actor_interface(&actor_ast)?;
            return Err(Diagnostic::new(toks[0].pos, "E_UNSUPPORTED",
                "namespace-scoped actor declarations and mtd methods are syntax-only, not browser-lowered"));
        }
    } else {
        parser::Parser::new(toks).parse_program()?
    };
    // Validate exports against the parsed top-level symbol table, never a
    // lexical occurrence inside a class, nested method or foreign prototype.
    visibility_lower::resolve_exports_with_modules(&mut visibility.exports, &program, &lowered_modules.modules)?;
    if visibility.exports.is_empty() {
        bounded_set_guest::lower(&mut program);
        bounded_set_guest::lower_map(&mut program);
    }
    let typed = if let Some((bodies, origin)) = return_origin {
        check::check_with_return_origin(&program, bodies, origin)?
    } else { check::check(&program)? };
    actor_stack_bound::verify(&typed)?;
    if javascript {
        if !visibility.exports.is_empty() { return Err(js_scalar::unsupported()); }
        return js_scalar::emit(&typed).map(String::into_bytes);
    }
    let mut bytes = if coverage {
        wasm::emit_function_coverage(&typed).map_err(|message| Diagnostic::new(
            Pos { line: 1, col: 1 }, "E_COVERAGE_UNSUPPORTED", message))?
    } else {
        wasm::emit(&typed)
    };
    visibility_lower::metadata(&mut bytes, &visibility.exports);
    if bytes.len() > wasm::MAX_OUTPUT {
        return Err(Diagnostic::new(
            Pos { line: 1, col: 1 },
            "E_OUTPUT_LIMIT",
            "generated module exceeds 1 MiB",
        ));
    }
    if let Some(slot) = capture { *slot = Some(typed); }
    Ok(bytes)
}

/// Browser host ABI (`atto-playground` compiler contract v2). One instance is
/// owned by one worker; callers copy results out before compiling again.
#[cfg(target_arch = "wasm32")]
mod abi {
    use super::*;
    use std::cell::RefCell;

    const ERROR_CAP: usize = 512;

    struct State {
        bytes: Vec<u8>,
        error: [u8; ERROR_CAP],
        line: u32,
        col: u32,
        project_error_file: u32,
    }

    thread_local! {
        static STATE: RefCell<State> = const { RefCell::new(State { bytes: Vec::new(), error: [0; ERROR_CAP], line: 0, col: 0, project_error_file: 0 }) };
    }
    static mut INPUT: [u8; SOURCE_CAP] = [0; SOURCE_CAP];

    #[no_mangle]
    pub extern "C" fn abi_version() -> u32 {
        ABI_VERSION
    }
    #[no_mangle]
    pub extern "C" fn input_ptr() -> u32 {
        std::ptr::addr_of_mut!(INPUT) as *mut u8 as usize as u32
    }
    #[no_mangle]
    pub extern "C" fn input_capacity() -> u32 {
        SOURCE_CAP as u32
    }
    #[no_mangle]
    pub extern "C" fn result_ptr() -> u32 {
        STATE.with(|s| s.borrow().bytes.as_ptr() as usize as u32)
    }
    #[no_mangle]
    pub extern "C" fn result_length() -> u32 {
        STATE.with(|s| s.borrow().bytes.len() as u32)
    }
    #[no_mangle]
    pub extern "C" fn error_ptr() -> u32 {
        STATE.with(|s| s.borrow().error.as_ptr() as usize as u32)
    }
    #[no_mangle]
    pub extern "C" fn error_line_number() -> u32 {
        STATE.with(|s| s.borrow().line)
    }
    #[no_mangle]
    pub extern "C" fn error_column_number() -> u32 {
        STATE.with(|s| s.borrow().col)
    }

    /// Returns 0 on success, 1 on a diagnostic. On error `result_length` is 0.
    #[no_mangle]
    pub extern "C" fn compile(length: i32) -> i32 {
        compile_mode(length, 0, 0)
    }

    #[no_mangle]
    pub extern "C" fn compile_strict_i64(length: i32) -> i32 {
        compile_mode(length, 1, 0)
    }

    #[no_mangle]
    pub extern "C" fn compile_js(length: i32) -> i32 {
        compile_mode(length, 2, 0)
    }

    /// Optional additive compiler-host ABI: source bytes followed by logical
    /// unit bytes in INPUT. The combined length is bounded by input_capacity().
    /// Status 0 => accepted JSONL; status 1 => diagnostic and empty result.
    /// No guest ABI change.
    #[no_mangle]
    pub extern "C" fn compile_index_facts_v1(length: i32, unit_length: i32) -> i32 {
        compile_mode(length, 3, unit_length)
    }

    /// Additive optional ABI: compile one length-framed project request in INPUT.
    /// Existing single-source ABI and guest imports are unchanged.
    #[no_mangle]
    pub extern "C" fn compile_project_v1(length: i32) -> i32 {
        compile_mode(length, 4, 0)
    }

    /// Optional opt-in transitive direct-function project profile.
    #[no_mangle]
    pub extern "C" fn compile_project_transitive_v1(length: i32) -> i32 {
        compile_mode(length, 5, 0)
    }

    /// Optional local package profile with an editable .atto.pkg.toml.
    #[no_mangle]
    pub extern "C" fn compile_project_package_v1(length: i32) -> i32 {
        compile_mode(length, 6, 0)
    }

    /// Optional project diagnostics v1: one-based ATP1 file ordinal, or
    /// zero for unknown/unattributed. Reset by every compilation mode.
    #[no_mangle]
    pub extern "C" fn project_error_file_v1() -> u32 {
        STATE.with(|s| s.borrow().project_error_file)
    }

    fn index_facts(source: &str, unit: &str) -> Result<Vec<u8>, Diagnostic> {
        use crate::index_export::{self, FactsContext};
        let pos = Pos { line: 1, col: 1 };
        if !super::valid_index_unit(unit) {
            return Err(Diagnostic::new(pos, "E_INDEX_UNIT_ID", "invalid logical unit path"));
        }
        // Root-only source identity: builtin library expansion may append
        // declarations whose spans do not belong to this source unit.
        if super::library::expand(source)? != source {
            return Err(Diagnostic::new(pos, "E_INDEX_PROFILE", "library-expanded units require dependency manifests"));
        }
        // Same checked compiler path as the ordinary browser export, with
        // the already-validated unchanged expansion and no external loader.
        index_export::begin();
        let result = super::compile_inner(source, None);
        let records = index_export::finish();
        result?;
        if records.is_empty() {
            return Err(Diagnostic::new(pos, "E_INDEX_PROFILE", "compiler path has no recorded checked functions"));
        }
        let digest = crate::sha256::hex_digest(source.as_bytes());
        let ctx = FactsContext { unit, source, source_sha256: &digest,
            compiler: "atto-source.rs", compiler_version: super::COMPILER_VERSION,
            compiler_git_sha: None, rejected: None };
        Ok(index_export::facts_lines(&records, &ctx).into_bytes())
    }

    fn compile_mode(length: i32, mode: u8, unit_length: i32) -> i32 {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.bytes = Vec::new();
            st.error = [0; ERROR_CAP];
            st.line = 0;
            st.col = 0;
            st.project_error_file = 0;
            let fail = |st: &mut State, d: Diagnostic| {
                let msg = d.render();
                let mut n = msg.len().min(ERROR_CAP - 1);
                while !msg.is_char_boundary(n) {
                    n -= 1;
                }
                st.error[..n].copy_from_slice(&msg.as_bytes()[..n]);
                st.line = d.pos.line;
                st.col = d.pos.col;
                1
            };
            if length < 0 || unit_length < 0 || length as usize > SOURCE_CAP
                || unit_length as usize > SOURCE_CAP - length as usize {
                return fail(
                    &mut st,
                    Diagnostic::new(
                        Pos { line: 1, col: 1 },
                        "E_SOURCE_LIMIT",
                        format!("source exceeds {SOURCE_CAP} UTF-8 bytes"),
                    ),
                );
            }
            // SAFETY: single-threaded wasm; the host wrote `length` bytes before calling.
            let input: &[u8] = unsafe {
                std::slice::from_raw_parts(std::ptr::addr_of!(INPUT).cast::<u8>(), length as usize)
            };
            if matches!(mode, 4..=6) {
                let result = match mode {
                    6 => super::browser_project_v1::compile_package_request(input).map_err(Into::into),
                    5 => super::browser_project_v1::compile_request_transitive_located(input),
                    _ => super::browser_project_v1::compile_request_located(input),
                };
                return match result {
                    Ok(bytes) => { st.bytes = bytes; 0 }
                    Err(d) => {
                        st.project_error_file = d.file_index.map_or(0, |i| u32::from(i) + 1);
                        fail(&mut st, d.diagnostic)
                    },
                };
            }
            let source = match std::str::from_utf8(input) {
                Ok(s) => s,
                Err(_) => {
                    return fail(
                        &mut st,
                        Diagnostic::new(Pos { line: 1, col: 1 }, "E_UTF8", "source is not valid UTF-8"),
                    )
                }
            };
            let unit = if mode == 3 {
                // SAFETY: length + unit_length was bounded above; synchronous host call.
                let raw = unsafe { std::slice::from_raw_parts(
                    std::ptr::addr_of!(INPUT).cast::<u8>().add(length as usize), unit_length as usize) };
                match std::str::from_utf8(raw) {
                    Ok(value) => value,
                    Err(_) => return fail(&mut st, Diagnostic::new(Pos {line:1,col:1}, "E_INDEX_UNIT_ID", "logical unit is not UTF-8")),
                }
            } else { "" };
            let result = match mode {
                3 => index_facts(source, unit),
                1 => super::compile_verified_strict(source),
                2 => super::compile_js(source).map(String::into_bytes),
                _ => super::compile(source),
            };
            match result {
                Ok(bytes) => {
                    st.bytes = bytes;
                    0
                }
                Err(d) => fail(&mut st, d),
            }
        })
    }
}

/// Pure phase-locked release arithmetic; not guest scheduler admission.
pub mod phase_locked_release;

/// Serialized host periodic cursor; no guest admission.
pub mod phase_locked_interval;

/// Trusted serialized virtual timer queue; not guest scheduling.
pub mod virtual_timer_host;

/// Synchronous host-side owner lease runtime adapter; not guest Wasm lowering.
pub mod owner_lease_runtime_v1;
