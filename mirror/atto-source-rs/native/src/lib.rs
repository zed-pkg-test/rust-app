//! Independent Rust Oreslang frontend, validated MIR and Cranelift backend.
pub mod cfg;
mod checked_i32_admission;
pub mod codegen;
pub mod effects;
pub mod flow;
pub mod frontend;
pub mod mir;
pub mod profile;
pub mod ref_codegen;
pub mod ref_layout;
pub mod safety;
mod source_identity;
pub mod static_facts;
pub mod tiering;

/// Compile a closed, uniformly unsigned scalar module to a native object.
/// The entry symbol is atto_guest_main (u64), not process main. Arithmetic
/// traps are target-native; no typed guest Error or effect certificate.
pub fn compile_checked_u64(source: &str) -> Result<Vec<u8>, String> {
    let module = mir::lower_unsigned(source)?;
    codegen::emit_unsigned_object(&module)
}

/// Compile a bounded, closed straight-line i32 module to a native object.
/// Entry symbol atto_guest_main has i32(i32) ABI. No implicit i64 widening,
/// control flow, heap or typed guest Error/effect-certificate claim.
pub fn compile_checked_i32(source: &str) -> Result<Vec<u8>, String> {
    let module = mir::lower_i32(source)?;
    codegen::emit_i32_object(&module)
}

/// General runtime-checked guarded i32 pilot, not the conservative static
/// admission profile. One public unary main; checked traps on executed paths.
pub fn compile_guarded_i32(source: &str) -> Result<Vec<u8>, String> {
    let module = mir::lower_guarded_i32(source)?;
    codegen::emit_guarded_i32_object(&module)
}

/// Conservative full-domain admission for the guarded single-function i32 subset.
/// Reject potentially overflowing paths before object emission; retain checked
/// arithmetic in the emitter as a defense-in-depth measure.
pub fn compile_static_checked_i32(source: &str) -> Result<Vec<u8>, String> {
    let module = mir::lower_guarded_i32(source)?;
    checked_i32_admission::admit(&module)?;
    codegen::emit_guarded_i32_object(&module)
}

/// Compile the current scalar grammar with opt-in signed i64 overflow traps.
/// No safety/effect certificate is emitted: those IR schemas cannot yet
/// express the new conditional integer-overflow failure edges.
pub fn compile_checked_i64(source: &str) -> Result<Vec<u8>, String> {
    compile_checked_i64_with_ref_layout(source, ref_layout::ManagedRefLayout::default())
}

/// Checked signed-i64 compilation with an explicit managed-reference layout.
/// The same validated MIR and overflow-trapping emitter are used in both modes.
pub fn compile_checked_i64_with_ref_layout(
    source: &str,
    managed_refs: ref_layout::ManagedRefLayout,
) -> Result<Vec<u8>, String> {
    let ast = frontend::parse(source).map_err(|e| e.to_string())?;
    let module = mir::lower_with_ref_layout(ast, managed_refs).map_err(|e| e.to_string())?;
    // Reuse the bounded traversal guard only; its v1 facts do not model
    // checked overflow edges and must not be published as a certificate.
    let _ = effects::export_effect_ir_checked(&module)?;
    codegen::emit_object_checked_i64(&module)
}

/// Compile the admitted scalar subset using the default managed-reference layout.
pub fn compile(source: &str) -> Result<Vec<u8>, String> {
    compile_with_ref_layout(source, ref_layout::ManagedRefLayout::default())
}

/// Compile while explicitly selecting the backend-neutral managed-reference layout.
/// Oreslang source does not expose a Ref<T>/pointer operation surface; this choice is
/// preserved in MIR for future actor/object lowering and static-analysis metadata.
pub fn compile_with_ref_layout(
    source: &str,
    managed_refs: ref_layout::ManagedRefLayout,
) -> Result<Vec<u8>, String> {
    let ast = frontend::parse(source).map_err(|e| e.to_string())?;
    let module = mir::lower_with_ref_layout(ast, managed_refs).map_err(|e| e.to_string())?;
    // Preserve mainline admission before ordinary code generation.
    effects::export_effect_ir_checked(&module)?;
    codegen::emit_object(&module)
}
/// Compile the native object AND verify a checked-in routine source registry
/// against the same independently parsed/validated Rust MIR.
///
/// This is a source-map-only admission slice. No log/span sites are instrumented,
/// no OpenTelemetry runtime is linked and no JIT generation is performed.
pub fn compile_with_source_ids(
    source: &str,
    source_unit: &str,
    registry_json: &str,
) -> Result<(Vec<u8>, serde_json::Value), String> {
    let ast = frontend::parse(source).map_err(|e| e.to_string())?;
    let module = mir::lower(ast).map_err(|e| e.to_string())?;
    let map = source_identity::verify_routines(&module, source_unit, registry_json)?;
    let _ = effects::export_effect_ir_checked(&module)?;
    let object = codegen::emit_object(&module)?;
    Ok((object, map))
}

/// Verify routine identities against THIS Rust compiler's checked guest MIR
/// without generating a native object. No probe/JIT execution is implied.
pub fn check_source_ids(
    source: &str,
    source_unit: &str,
    registry_json: &str,
) -> Result<serde_json::Value, String> {
    let ast = frontend::parse(source).map_err(|e| e.to_string())?;
    let module = mir::lower(ast).map_err(|e| e.to_string())?;
    // Maintain the same bounded MIR traversal as object compilation.
    let _ = effects::export_effect_ir_checked(&module)?;
    source_identity::verify_routines(&module, source_unit, registry_json)
}

/// Propose an updated routine-only registry after parsing and typechecking
/// this backend's actual guest source. New IDs must be generated by the caller
/// using operating-system cryptographic randomness; existing IDs are stable.
pub fn sync_source_ids<F>(
    source: &str,
    source_unit: &str,
    previous_registry: &str,
    moved_from: Option<&str>,
    create_id: F,
) -> Result<serde_json::Value, String>
where
    F: FnMut() -> Result<String, String>,
{
    let ast = frontend::parse(source).map_err(|e| e.to_string())?;
    let module = mir::lower(ast).map_err(|e| e.to_string())?;
    let _ = effects::export_effect_ir_checked(&module)?;
    source_identity::sync_routines(
        &module,
        source_unit,
        previous_registry,
        moved_from,
        create_id,
    )
}

/// Locate only *compiled, checked* routine IDs. Log-site lookup must continue
/// to fail closed until the Rust frontend has compiler-owned log lowering.
/// This does not attest to which binary version is currently deployed.
pub fn locate_source_routine(
    source: &str,
    source_unit: &str,
    registry_json: &str,
    requested_id: &str,
) -> Result<serde_json::Value, String> {
    if !requested_id.starts_with("rid_") {
        return Err(
            "only verified routine IDs can be located; site IDs require real guest log lowering"
                .into(),
        );
    }
    let source_map = check_source_ids(source, source_unit, registry_json)?;
    for function in source_map["functions"]
        .as_array()
        .ok_or("invalid validated source map")?
    {
        if function["routine_id"].as_str() == Some(requested_id) {
            return Ok(serde_json::json!({
                "status": "verified_source_only_not_deployed_binary",
                "source_unit": source_unit,
                "routine_id": requested_id,
                "symbol": function["symbol"],
                "instrumented": false
            }));
        }
    }
    Err("requested routine ID does not refer to a checked callable in this source unit".into())
}

/// Generate the object and its conservative effect-IR model from precisely
/// one parsed + type-checked Oreslang MIR. This is model conformance evidence,
/// not authenticated compiler provenance or physical hard-RT certification.
pub fn compile_with_effect_ir(source: &str) -> Result<(Vec<u8>, serde_json::Value), String> {
    let ast = frontend::parse(source).map_err(|e| e.to_string())?;
    let module = mir::lower(ast).map_err(|e| e.to_string())?;
    let effects = effects::export_effect_ir_checked(&module)?;
    let object = codegen::emit_object(&module)?;
    Ok((object, effects))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compiles_real_native_object() {
        let result = compile(
            "pub fnc main(): int { return add(40,2); }\nfnc add(int a,int b): int { return a+b; }",
        );
        assert!(result.is_ok(), "{result:?}");
        let object = result.unwrap();
        assert!(!object.is_empty());
        #[cfg(target_os = "linux")]
        assert!(object.starts_with(b"\x7fELF"));
    }
    #[test]
    fn paired_mode_uses_current_scalar_mir_and_call_graph() {
        let input =
            "pub fnc main(): int { return add(40,2); }\nfnc add(int a,int b): int { return a+b; }";
        let (object, effects) = compile_with_effect_ir(input).unwrap();
        assert!(!object.is_empty());
        assert_eq!(effects["functions"][0]["operations"][2]["kind"], "call");
        assert_eq!(effects["functions"][0]["operations"][2]["target"], "add");
        assert_eq!(
            effects["functions"][1]["operations"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
    }
    #[test]
    fn independently_compiles_object_and_verified_source_map() {
        let source = "pub fnc main(): int { return 42; }";
        let registry = r#"{
          "schema":"atto.telemetry.source-ids.v1",
          "routines":[{"id":"rid_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "source":"examples/main.atto","symbol":"main():int"}],
          "sites":[]}"#;
        let (native, source_map) =
            compile_with_source_ids(source, "examples/main.atto", registry).unwrap();
        assert!(!native.is_empty());
        assert_eq!(source_map["backend"], "oreslang-source.rs");
        assert_eq!(
            source_map["functions"][0]["routine_id"],
            "rid_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        );
        assert_eq!(source_map["instrumentation_status"], "not_implemented");
        // Source identity metadata is not evidence of an emitted runtime probe.
        assert_eq!(source_map["sites"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn checked_routine_lookup_matches_independent_scalar_mir() {
        let source = "pub fnc main(): int { return 42; }";
        let registry = r#"{
          "schema":"atto.telemetry.source-ids.v1",
          "routines":[{"id":"rid_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "source":"examples/main.atto","symbol":"main():int"}],
          "sites":[]}"#;
        let checked = check_source_ids(source, "examples/main.atto", registry).unwrap();
        assert_eq!(
            checked["functions"][0]["routine_id"],
            "rid_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        );
        let located = locate_source_routine(
            source,
            "examples/main.atto",
            registry,
            "rid_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        )
        .unwrap();
        assert_eq!(located["symbol"], "main():int");
        assert_eq!(
            located["status"],
            "verified_source_only_not_deployed_binary"
        );
        assert_eq!(located["instrumented"], false);
        assert!(locate_source_routine(
            source,
            "examples/main.atto",
            registry,
            "sid_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        )
        .unwrap_err()
        .contains("site IDs require real guest"));
        assert!(locate_source_routine(
            source,
            "examples/main.atto",
            registry,
            "rid_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
        )
        .unwrap_err()
        .contains("does not refer"));
    }

    #[test]
    fn paired_mode_rejects_unverified_actor_syntax() {
        assert!(compile_with_effect_ir("define actor Foo as end").is_err());
    }
    #[test]
    fn native_managed_ref_layout_compiles_same_scalar_semantics() {
        let result = compile_with_ref_layout(
            "pub fnc main(): int { return 42; }",
            ref_layout::ManagedRefLayout::native(),
        );
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn rejects_unsupported_actor_syntax() {
        assert!(compile("define actor Foo as end").is_err());
    }
}
