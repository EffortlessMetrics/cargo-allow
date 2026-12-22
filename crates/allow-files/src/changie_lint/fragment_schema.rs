//! Config-derived fragment JSON Schema projection (#3613 PR D).
//!
//! `fragment_json_schema` projects the already-compiled
//! `ChangieCompiledFragmentContractV1` into a JSON Schema Draft 2020-12
//! document plus schema-association metadata. The compiled contract is
//! the only semantic input — this module contains no second rule
//! evaluator. Where JSON Schema cannot express a constraint (numeric
//! bounds on string-valued integers, runtime/template semantics), the
//! schema annotates honestly with namespaced `x-changie-*` metadata and
//! the Rust sensor stays authoritative.

use crate::changie::ChangieContentIdentity;
use crate::changie_lint::compiled_contract::{
    ChangieCompiledFragmentContractV1, ChoiceType, CompiledChoice, CompiledKind, active_choices,
};
use crate::changie_lint::sensor::ChangieSensor;

/// Namespaced annotation prefix binding schema fields to sensor semantics.
pub const CHANGIE_ANNOTATION_PREFIX: &str = "x-changie";

/// The emitted schema document, deterministic under equal contracts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangieFragmentSchemaV1 {
    pub schema_text: String,
    pub schema_digest: ChangieContentIdentity,
    /// Changie.* sensor rule IDs the schema can express; rules that stay
    /// Rust-only are absent by design and remain in the sensor.
    pub expressible_rule_ids: Vec<&'static str>,
}

/// Versioned editor-association descriptor (#3613). No absolute
/// checkout paths; the config identity and digest make config changes
/// stale the association.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangieFragmentSchemaAssociationV1 {
    pub compatibility_generation: &'static str,
    pub config_path: String,
    pub config_content_identity: ChangieContentIdentity,
    pub schema_id: String,
    pub schema_digest: ChangieContentIdentity,
    pub fragment_path_patterns: Vec<String>,
    pub source_subject: &'static str,
    pub completeness: &'static str,
    pub limitations: Vec<String>,
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", allow_core::json_escape(text))
}

fn strings<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
    items.into_iter().map(quoted).collect::<Vec<_>>().join(", ")
}

fn schema_id(compiled: &ChangieCompiledFragmentContractV1) -> String {
    // The digest contains a colon, which cannot appear in the first
    // segment of a relative URI. Use one absolute, offline identifier.
    format!("urn:cargo-allow:changie-fragment:v1:{}", compiled.digest)
}

/// Project the compiled contract into the fragment schema. Conditional
/// properties belong to their active kind, in declaration order.
pub fn fragment_json_schema(
    compiled: &ChangieCompiledFragmentContractV1,
) -> ChangieFragmentSchemaV1 {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"$schema\": \"https://json-schema.org/draft/2020-12/schema\",\n");
    out.push_str(&format!("  \"$id\": \"{}\",\n", schema_id(compiled)));
    out.push_str(&format!(
        "  \"title\": \"Changie fragment authoring contract (contract {})\",\n",
        compiled.digest
    ));
    out.push_str(&format!(
        "  \"{CHANGIE_ANNOTATION_PREFIX}-compatibility-generation\": \"{}\",\n",
        compiled.generation
    ));
    out.push_str(&format!(
        "  \"{CHANGIE_ANNOTATION_PREFIX}-contract-digest\": \"{}\",\n",
        compiled.digest
    ));
    // Honest completeness binding: the schema expresses the static
    // authoring contract only (limitation 7 negative control).
    out.push_str(&format!(
        "  \"{CHANGIE_ANNOTATION_PREFIX}-claim-boundary\": \"static authoring contract only; the Rust sensor remains authoritative; no render, batch, merge, or template proof\",\n"
    ));
    if let Some(last) = compiled.opaque_limitations.last() {
        // Preserve the legacy scalar seen by last-key-wins readers. A
        // repeated key silently dropped every other limitation.
        out.push_str(&format!(
            "  \"{CHANGIE_ANNOTATION_PREFIX}-limitation\": {},\n",
            quoted(last)
        ));
        if compiled.opaque_limitations.len() > 1 {
            out.push_str(&format!(
                "  \"{CHANGIE_ANNOTATION_PREFIX}-limitations\": [{}],\n",
                strings(compiled.opaque_limitations.iter().copied())
            ));
        }
    }

    out.push_str("  \"type\": \"object\",\n");
    out.push_str("  \"additionalProperties\": false,\n");
    out.push_str("  \"properties\": {\n");
    out.push_str("    \"kind\": {\n");
    out.push_str("      \"type\": \"string\",\n");
    if !compiled.kinds.is_empty() {
        out.push_str(&format!(
            "      \"enum\": [{}],\n",
            strings(compiled.kinds.iter().map(|kind| kind.label.as_str()))
        ));
    }
    out.push_str(&format!(
        "      \"{CHANGIE_ANNOTATION_PREFIX}-rule\": \"changie.fragment.kind_unknown\"\n"
    ));
    out.push_str("    },\n");

    if !compiled.projects.is_empty() {
        out.push_str("    \"project\": {\n");
        out.push_str("      \"type\": \"string\",\n");
        // Canonical persisted identity is the project key, never the
        // display label (negative control 4).
        out.push_str(&format!(
            "      \"enum\": [{}],\n",
            strings(compiled.projects.iter().map(|project| project.key.as_str()))
        ));
        out.push_str(&format!(
            "      \"{CHANGIE_ANNOTATION_PREFIX}-identity\": \"canonical-key\",\n"
        ));
        out.push_str(&format!(
            "      \"{CHANGIE_ANNOTATION_PREFIX}-rule\": \"changie.fragment.project_not_canonical\"\n"
        ));
        out.push_str("    },\n");
    }

    if !compiled.components.is_empty() {
        out.push_str("    \"component\": {\n");
        out.push_str("      \"type\": \"string\",\n");
        out.push_str(&format!(
            "      \"enum\": [{}],\n",
            strings(compiled.components.iter().map(String::as_str))
        ));
        out.push_str(&format!(
            "      \"{CHANGIE_ANNOTATION_PREFIX}-rule\": \"changie.fragment.component_unknown\"\n"
        ));
        out.push_str("    },\n");
    }

    // A root constraint cannot be relaxed later by an if/then branch.
    // Leave the field in the closed root vocabulary and put its entire
    // schema on the active branch when the choice varies by kind.
    let conditional_body = compiled.kinds.iter().any(|kind| kind.skip_body);
    let conditional_custom = compiled.kinds.iter().any(|kind| kind.skip_global_choices)
        || compiled
            .choices
            .iter()
            .any(|choice| !choice.scope.is_global());
    out.push_str("    \"body\": ");
    if conditional_body {
        out.push_str("{}");
    } else {
        out.push_str(&body_schema(compiled));
    }
    out.push_str(",\n");

    // Changie 1.25 can write time even when the config omits timeFormat.
    out.push_str("    \"time\": {\n");
    if compiled.time_format.is_some() {
        out.push_str("      \"type\": \"string\",\n");
        out.push_str("      \"format\": \"date-time\",\n");
    } else {
        out.push_str("      \"type\": [\"string\", \"null\"],\n");
        out.push_str(&format!(
            "      \"pattern\": {},\n",
            quoted(super::fragment_rules::OPTIONAL_TIME_PATTERN)
        ));
    }
    out.push_str(&format!(
        "      \"{CHANGIE_ANNOTATION_PREFIX}-rule\": \"changie.fragment.time_invalid\"\n"
    ));
    out.push_str("    },\n");

    out.push_str("    \"custom\": ");
    if conditional_custom {
        out.push_str("{}");
    } else {
        out.push_str(&custom_schema(compiled.choices.iter()));
    }
    out.push_str("\n  }");

    // Base required fields.
    let mut required: Vec<&str> = Vec::new();
    if !compiled.kinds.is_empty() {
        required.push("kind");
    }
    if !compiled.projects.is_empty() {
        required.push("project");
    }
    if !compiled.components.is_empty() {
        required.push("component");
    }
    if !conditional_body {
        required.push("body");
    }
    if !conditional_custom && compiled.choices.iter().any(|choice| !choice.optional) {
        required.push("custom");
    }
    if compiled.time_format.is_some() {
        required.push("time");
    }
    if !required.is_empty() {
        out.push_str(",\n  \"required\": [");
        out.push_str(
            &required
                .iter()
                .map(|field| format!("\"{field}\""))
                .collect::<Vec<_>>()
                .join(", "),
        );
        out.push(']');
    }

    // Kind-specific branches: skipBody, skipGlobalChoices,
    // additionalChoices, in compiled kind order with stable IDs.
    if !compiled.kinds.is_empty() {
        out.push_str(",\n  \"allOf\": [\n");
        let branches: Vec<String> = compiled
            .kinds
            .iter()
            .map(|kind| kind_branch(compiled, kind, conditional_body, conditional_custom))
            .collect();
        out.push_str(&branches.join(",\n"));
        out.push_str("\n  ]");
    }

    out.push_str("\n}\n");

    let schema_digest = ChangieContentIdentity::of(out.as_bytes());
    ChangieFragmentSchemaV1 {
        schema_text: out,
        schema_digest,
        expressible_rule_ids: expressible_rules(compiled),
    }
}

// JSON Schema counts Unicode code points. A valid UTF-8 scalar occupies
// one to four bytes. Enforce the exact minimum for ASCII and only necessary
// bounds otherwise. The sensor checks the actual byte length in all cases.
fn byte_length_fields(min: usize, max: Option<usize>) -> Vec<String> {
    let mut fields = vec![format!(
        "\"{CHANGIE_ANNOTATION_PREFIX}-length-semantics\": \"{}\"",
        super::fragment_rules::BODY_LENGTH_SEMANTICS
    )];
    if min > 0 {
        fields.push(format!("\"minLength\": {}", min.div_ceil(4)));
        fields.push(format!("\"{CHANGIE_ANNOTATION_PREFIX}-min-bytes\": {min}"));
        if min > 1 {
            fields.push(r#""if": {"pattern": "^[\\x00-\\x7F]*$"}"#.into());
            fields.push(format!("\"then\": {{\"minLength\": {min}}}"));
        }
    }
    if let Some(max) = max {
        fields.push(format!("\"maxLength\": {max}"));
        fields.push(format!("\"{CHANGIE_ANNOTATION_PREFIX}-max-bytes\": {max}"));
    }
    fields
}

fn body_schema(compiled: &ChangieCompiledFragmentContractV1) -> String {
    // Match str::trim's Unicode White_Space set. JavaScript \s additionally
    // includes U+FEFF and omits U+0085. JSON decodes the escapes before the
    // regex engine sees the class, including in non-JavaScript validators.
    const NON_BLANK: &str = concat!(
        r#""pattern": "[^\u0009-\u000D\u0020\u0085\u00A0\u1680"#,
        r#"\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]""#,
    );
    let mut fields = vec![r#""type": "string""#.into(), NON_BLANK.into()];
    fields.extend(byte_length_fields(
        compiled.body.min_length.unwrap_or(0).max(1),
        compiled.body.max_length,
    ));
    fields.push(format!(
        "\"{CHANGIE_ANNOTATION_PREFIX}-rule\": \"changie.fragment.body_too_short\""
    ));
    format!("{{\n      {}\n    }}", fields.join(",\n      "))
}

fn choice_schema(choice: &CompiledChoice) -> String {
    // Changie persists strings. The sensor also accepts an authored
    // YAML integer for an integer choice, including in required fields.
    let types = if choice.choice_type == ChoiceType::Int {
        r#"["string", "integer"]"#
    } else {
        r#""string""#
    };
    let mut fields = vec![format!("\"type\": {types}")];
    match choice.choice_type {
        ChoiceType::String | ChoiceType::Block => {
            let minimum = choice
                .min_length
                .unwrap_or(0)
                .max(usize::from(!choice.optional));
            fields.extend(byte_length_fields(minimum, choice.max_length));
        }
        ChoiceType::Int => {
            fields.push(r#""pattern": "^[+-]?[0-9]+$""#.into());
            // Some validators match $ before a final newline.
            fields.push(r#""not": {"type": "string", "pattern": "\\n"}"#.into());
            fields.push(format!("\"{CHANGIE_ANNOTATION_PREFIX}-type\": \"int\""));
            if let Some(min) = choice.min_int {
                fields.push(format!("\"{CHANGIE_ANNOTATION_PREFIX}-min-int\": {min}"));
            }
            if let Some(max) = choice.max_int {
                fields.push(format!("\"{CHANGIE_ANNOTATION_PREFIX}-max-int\": {max}"));
            }
            fields.push(format!(
                "\"{CHANGIE_ANNOTATION_PREFIX}-note\": \"numeric bounds are annotated, not JSON-Schema-enforced; the Rust sensor validates them\""
            ));
        }
        ChoiceType::Enum => {
            if !choice.enum_options.is_empty() {
                fields.push(format!(
                    "\"enum\": [{}]",
                    strings(choice.enum_options.iter().map(String::as_str))
                ));
            }
        }
    }
    let value = format!("{{\n          {}\n        }}", fields.join(",\n          "));
    // The sensor treats null and an empty scalar as an omitted choice
    // before checking its type, enum options or length.
    let key = quoted(&choice.key);
    if choice.optional {
        format!(r#"{key}: {{"anyOf": [{{"enum": [null, ""]}}, {value}]}}"#)
    } else {
        format!("{key}: {value}")
    }
}

fn custom_schema<'a>(choices: impl IntoIterator<Item = &'a CompiledChoice>) -> String {
    let mut properties = Vec::new();
    let mut required = Vec::new();
    for choice in choices {
        properties.push(choice_schema(choice));
        if !choice.optional {
            required.push(choice.key.as_str());
        }
    }
    let shape = if required.is_empty() {
        r#"["object", "null"]"#
    } else {
        r#""object""#
    };
    let mut out = format!("{{\n      \"type\": {shape},\n      \"additionalProperties\": false");
    if !properties.is_empty() {
        out.push_str(&format!(
            ",\n      \"properties\": {{\n        {}\n      }}",
            properties.join(",\n        ")
        ));
        if !required.is_empty() {
            out.push_str(&format!(",\n      \"required\": [{}]", strings(required)));
        }
        out.push_str(&format!(
            ",\n      \"{CHANGIE_ANNOTATION_PREFIX}-rule\": \"changie.fragment.custom_missing\""
        ));
    }
    out.push_str("\n    }");
    out
}

fn kind_branch(
    compiled: &ChangieCompiledFragmentContractV1,
    kind: &CompiledKind,
    conditional_body: bool,
    conditional_custom: bool,
) -> String {
    let label = quoted(&kind.label);
    let mut branch = format!(
        "    {{\n      \"if\": {{\"properties\": {{\"kind\": {{\"const\": {label}}}}}, \"required\": [\"kind\"]}},\n      \"then\": {{\n        \"{CHANGIE_ANNOTATION_PREFIX}-kind-branch\": {label},\n"
    );
    let mut required = Vec::new();
    let mut properties = Vec::new();
    if kind.skip_body {
        branch.push_str(&format!(
            "        \"{CHANGIE_ANNOTATION_PREFIX}-body-required\": false,\n"
        ));
    } else if conditional_body {
        required.push("body");
        properties.push(format!("\"body\": {}", body_schema(compiled)));
    }
    if conditional_custom {
        let active = active_choices(compiled, &kind.label);
        if active.iter().any(|choice| !choice.optional) {
            required.push("custom");
        }
        properties.push(format!("\"custom\": {}", custom_schema(active)));
    }
    if !required.is_empty() {
        branch.push_str(&format!("        \"required\": [{}],\n", strings(required)));
    }
    branch.push_str(&format!(
        "        \"properties\": {{{}}}\n      }}\n    }}",
        properties.join(", ")
    ));
    branch
}

fn expressible_rules(compiled: &ChangieCompiledFragmentContractV1) -> Vec<&'static str> {
    let mut rules = vec![
        "changie.fragment.kind_unknown",
        "changie.fragment.body_too_short",
        "changie.fragment.body_too_long",
        "changie.fragment.custom_missing",
        "changie.fragment.custom_unknown_value",
        "changie.fragment.custom_out_of_range",
        "changie.fragment.time_invalid",
    ];
    if !compiled.projects.is_empty() {
        rules.push("changie.fragment.project_not_canonical");
        rules.push("changie.fragment.project_unknown");
    }
    if !compiled.components.is_empty() {
        rules.push("changie.fragment.component_unknown");
    }
    rules
}

/// Association metadata for schema-aware editors. The fragment patterns
/// derive from the config's own discovery semantics: direct-child
/// `.yaml` under `<changesDir>/<unreleasedDir>`.
pub fn fragment_schema_association(
    compiled: &ChangieCompiledFragmentContractV1,
    schema: &ChangieFragmentSchemaV1,
    config_path: &str,
    root: &str,
) -> ChangieFragmentSchemaAssociationV1 {
    let pattern = format!("{root}/*.yaml");
    ChangieFragmentSchemaAssociationV1 {
        compatibility_generation: compiled.generation,
        config_path: config_path.to_string(),
        config_content_identity: compiled.config_identity,
        schema_id: schema_id(compiled),
        schema_digest: schema.schema_digest,
        fragment_path_patterns: vec![pattern],
        source_subject: "saved-worktree",
        completeness: if compiled.opaque_limitations.is_empty() {
            "complete"
        } else {
            "not-proven"
        },
        limitations: compiled
            .opaque_limitations
            .iter()
            .map(|limitation| limitation.to_string())
            .collect(),
    }
}

/// The sensor's facade accessor for the schema projection.
impl ChangieSensor {
    /// Project the compiled contract into the fragment JSON Schema.
    pub fn fragment_schema(
        &self,
        compiled: &ChangieCompiledFragmentContractV1,
    ) -> ChangieFragmentSchemaV1 {
        fragment_json_schema(compiled)
    }
}

#[cfg(test)]
#[path = "fragment_schema_tests.rs"]
mod fragment_schema_tests;
