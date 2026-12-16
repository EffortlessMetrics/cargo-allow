use crate::contracts::DOCTOR_ARTIFACT;
use crate::evidence_repair::{
    EvidenceRepairQueue, evidence_repair_queues_from_counts, push_evidence_repair_queue_json_fields,
};
use crate::json::{bool_json, option_json, push_json_fixed_artifact_preamble};
use crate::{CLAIM_BOUNDARY_TEXT, DoctorReport, InventoryContext, Style, sanitize_terminal_text};
use allow_core::json_escape;

pub fn render_doctor_human(facts: DoctorReport<'_>) -> String {
    render_doctor_human_styled(facts, Style::PLAIN)
}

pub fn render_doctor_human_styled(facts: DoctorReport<'_>, style: Style) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "source tree root: {}\n",
        sanitize_terminal_text(facts.source_tree_root)
    ));
    out.push_str(&format!("root discovery: {}\n", facts.root_discovery));
    match (facts.config_path, facts.config_diagnostic) {
        (Some(path), _) => {
            out.push_str(&format!("config: {}\n", sanitize_terminal_text(path)));
            if let Some(schema_version) = facts.config_schema_version {
                out.push_str(&format!(
                    "policy schema version: {}\n",
                    sanitize_terminal_text(schema_version)
                ));
            }
            if let Some(policy) = facts.config_policy {
                out.push_str(&format!("policy: {}\n", sanitize_terminal_text(policy)));
            }
            if let Some(owner) = facts.config_owner {
                out.push_str(&format!(
                    "policy owner: {}\n",
                    sanitize_terminal_text(owner)
                ));
            }
            if let Some(status) = facts.config_status {
                out.push_str(&format!(
                    "policy status: {}\n",
                    sanitize_terminal_text(status)
                ));
            }
            out.push_str(&format!(
                "config status: {}{}\n",
                style.status(
                    config_status_label(facts.config_valid),
                    config_status_label(facts.config_valid)
                ),
                config_status_diagnostic_suffix(facts.config_valid, facts.config_diagnostic)
            ));
            if let Some(provenance) = facts.config_provenance {
                out.push_str(&format!(
                    "config provenance: source={} precedence={}\n",
                    provenance.source,
                    provenance.precedence.unwrap_or("unavailable")
                ));
            }
            if facts.config_valid == Some(false) && facts.broken_evidence_links.unwrap_or(0) == 0 {
                out.push_str("config repair: inspect the diagnostic above. For a legacy policy, review a migration draft before updating the ledger.\n");
                if let Some(check) = scoped_command(facts, &["check", "--mode", "no-new"]) {
                    out.push_str(&format!("  Validate the selected policy with `{check}`.\n"));
                }
            }
            if let Some(count) = facts.broken_evidence_links {
                out.push_str(&format!("broken evidence links: {count}\n"));
                if count > 0
                    && let Some(command) = scoped_command(
                        facts,
                        &["worklist", "--broken-evidence", "--format", "json"],
                    )
                {
                    out.push_str(&format!("broken evidence worklist: {command}\n"));
                }
            }
            if let Some(count) = facts.weak_evidence_references {
                out.push_str(&format!("weak evidence/link references: {count}\n"));
                if count > 0
                    && let Some(command) =
                        scoped_command(facts, &["worklist", "--weak-evidence", "--format", "json"])
                {
                    out.push_str(&format!("weak evidence worklist: {command}\n"));
                }
            }
        }
        (None, Some(diagnostic)) => {
            out.push_str(&format!(
                "config: not found\n  {}\n",
                sanitize_terminal_text(diagnostic)
            ));
        }
        (None, None) => {
            out.push_str("config: not found\n");
            if let Some(init) = scoped_command(facts, &["init", "--dry-run"]) {
                out.push_str(&format!("  Preview a starter policy with `{init}`.\n"));
            } else {
                out.push_str(
                    "  Verify the selected root and policy path before creating a policy.\n",
                );
            }
            if let Some(audit) = scoped_command(facts, &["audit"]) {
                out.push_str(&format!(
                    "  See findings without a policy with `{audit}`.\n"
                ));
            }
        }
    }
    out.push_str(&format!(
        "inventory: source_tree/source_syntax via {}{}\n",
        facts.inventory_source,
        doctor_inventory_suffix(facts)
    ));
    out.push_str(&format!(
        "Rust scanner: completeness={} files considered={} scanned={} skipped={} parse errors={}\n",
        facts.rust_scanner_completeness,
        facts.rust_files_considered,
        facts.rust_files_scanned,
        facts.rust_files_skipped,
        facts.rust_files_with_parse_errors
    ));
    if facts.rust_files_skipped > 0 {
        out.push_str(&format!(
            "Rust scanner warning: {} file(s) skipped (read failed, non-UTF-8, or unsupported size)\n",
            facts.rust_files_skipped
        ));
    }
    if facts.empty_git_tracked {
        out.push_str(
            "inventory warning: git reported no tracked files; newly initialized repos need `git add` or `--include-untracked` before cargo-allow scans source files\n",
        );
    }
    if facts.deleted_tracked_files > 0 {
        out.push_str(&format!(
            "inventory warning: {} tracked file(s) absent from the worktree; \
             these paths are excluded from the scan (check out the worktree or \
             restore the files to restore coverage)\n",
            facts.deleted_tracked_files
        ));
    }
    if let Some(git_error) = facts.git_inventory_error {
        out.push_str(&format!(
            "inventory warning: git ls-files failed; fell back to filesystem \
             scan — git error: {git_error}\n"
        ));
    }
    if facts.skipped_paths > 0 {
        out.push_str(&format!(
            "inventory warning: {} path(s) skipped due to I/O errors (permission \
             denied, etc.); these paths are excluded from the scan\n",
            facts.skipped_paths
        ));
    }
    if facts.submodule_paths > 0 {
        out.push_str(&format!(
            "inventory note: {} submodule(s) detected; submodule contents are \
             not scanned (run cargo-allow inside each submodule for coverage)\n",
            facts.submodule_paths
        ));
    }
    if facts.reparse_skipped_paths > 0 {
        out.push_str(&format!(
            "inventory warning: {} path(s) live behind directory links \
             (junctions); these alias paths are excluded so their targets are \
             not counted twice and coverage is disclosed as partial (#4677)\n",
            facts.reparse_skipped_paths
        ));
    }
    append_file_family_doctor_human(facts, &mut out);
    append_federation_doctor_human(facts, &mut out, style);
    // `--quiet` drops the claim boundary the same way the check report does
    // (#4630): every config, scanner, and federation diagnostic stays.
    if !crate::contracts::is_quiet() {
        out.push_str(CLAIM_BOUNDARY_TEXT);
    }
    out
}

fn append_file_family_doctor_human(facts: DoctorReport<'_>, out: &mut String) {
    if facts.file_family_rules.is_empty() {
        out.push_str("custom file families: none configured\n");
    } else {
        out.push_str(&format!(
            "custom file families: {} configured\n",
            facts.file_family_rules.len()
        ));
        for rule in facts.file_family_rules {
            out.push_str(&format!(
                "  - {} family={} glob={} matched files={}\n",
                rule.id, rule.family, rule.glob, rule.matched_files
            ));
        }
    }
    if facts.file_family_conflicts.is_empty() {
        out.push_str("custom file family conflicts: none\n");
    } else {
        out.push_str(&format!(
            "custom file family conflicts: {}\n",
            facts.file_family_conflicts.len()
        ));
        for conflict in facts.file_family_conflicts {
            out.push_str(&format!(
                "  - {} rules={} families={}\n",
                conflict.path,
                conflict.rule_ids.join(","),
                conflict.families.join(",")
            ));
        }
    }
}

fn append_federation_doctor_human(facts: DoctorReport<'_>, out: &mut String, style: Style) {
    if !facts.federation_config_found {
        out.push_str("federation config: not found\n");
        return;
    }
    if let Some(path) = facts.federation_config_path {
        out.push_str(&format!("federation config: {path}\n"));
    }
    if let Some(provenance) = federation_config_provenance(facts) {
        out.push_str(&format!("federation config provenance: {provenance}\n"));
    }
    out.push_str(&format!(
        "federation config status: {}\n",
        style.status(
            federation_status_label(facts.federation_config_valid),
            federation_status_label(facts.federation_config_valid),
        )
    ));
    if let Some(ledgers) = facts.configured_ledgers {
        out.push_str(&format!("configured ledgers: {}\n", ledgers.len()));
        for ledger in ledgers {
            out.push_str(&format!(
                "  - {} ({}) role={} dialect={} mode={} priority={}",
                ledger.id, ledger.path, ledger.role, ledger.dialect, ledger.mode, ledger.priority
            ));
            if !ledger.lanes.is_empty() {
                out.push_str(&format!(" lanes={}", ledger.lanes.join(",")));
            }
            if let Some(mirrors) = ledger.mirrors {
                out.push_str(&format!(" mirrors={mirrors}"));
            }
            out.push('\n');
        }
    }
    if let Some(diagnostics) = facts.federation_diagnostics {
        for diagnostic in diagnostics {
            out.push_str(&format!(
                "federation {}: {}\n",
                diagnostic.kind, diagnostic.message
            ));
        }
    }
    if let Some(divergences) = facts.federation_divergences {
        for divergence in divergences {
            out.push_str(&format!(
                "federation {}: {}\n",
                divergence.kind, divergence.message
            ));
        }
    }
}

pub fn render_doctor_json(facts: DoctorReport<'_>) -> String {
    let mut out = String::new();
    out.push_str("{\n");
    push_json_fixed_artifact_preamble(
        &mut out,
        DOCTOR_ARTIFACT,
        InventoryContext::source_syntax(
            facts.inventory_source,
            Some(facts.source_tree_root),
            Some(facts.files_scanned),
        )
        .with_empty_git_tracked(facts.empty_git_tracked)
        .with_completeness(facts.inventory_completeness),
    );
    out.push_str("  \"root\": {\n");
    out.push_str(&format!(
        "    \"path\": \"{}\",\n",
        json_escape(facts.source_tree_root)
    ));
    out.push_str(&format!(
        "    \"discovery\": \"{}\"\n",
        json_escape(facts.root_discovery)
    ));
    out.push_str("  },\n");
    out.push_str("  \"config\": {\n");
    let mut config_fields = vec![format!(
        "    \"found\": {}",
        bool_json(facts.config_path.is_some())
    )];
    push_optional_string_field(&mut config_fields, "path", facts.config_path);
    push_optional_string_field(
        &mut config_fields,
        "schema_version",
        facts.config_schema_version,
    );
    push_optional_string_field(&mut config_fields, "policy", facts.config_policy);
    push_optional_string_field(&mut config_fields, "owner", facts.config_owner);
    push_optional_string_field(&mut config_fields, "status", facts.config_status);
    if let Some(provenance) = facts.config_provenance {
        let precedence = provenance
            .precedence
            .map(|value| format!(", \"precedence\": \"{}\"", json_escape(value)))
            .unwrap_or_default();
        config_fields.push(format!(
            "    \"provenance\": {{\"source\": \"{}\"{precedence}}}",
            json_escape(provenance.source)
        ));
    }
    if let Some(valid) = facts.config_valid {
        config_fields.push(format!("    \"valid\": {}", bool_json(valid)));
    }
    push_optional_string_field(&mut config_fields, "diagnostic", facts.config_diagnostic);
    if facts.config_path.is_none() && facts.config_diagnostic.is_none() {
        let init = scoped_command(facts, &["init", "--dry-run"]);
        push_optional_string_field(
            &mut config_fields,
            "suggested_init_command",
            init.as_deref(),
        );
    }
    if let Some(count) = facts.broken_evidence_links {
        config_fields.push(format!("    \"broken_evidence_links\": {count}"));
    }
    if let Some(count) = facts.weak_evidence_references {
        config_fields.push(format!("    \"weak_evidence_references\": {count}"));
    }
    if facts.deleted_tracked_files > 0 {
        config_fields.push(format!(
            "    \"deleted_tracked_files\": {}",
            facts.deleted_tracked_files
        ));
    }
    if let Some(git_error) = facts.git_inventory_error {
        config_fields.push(format!(
            "    \"git_inventory_error\": \"{}\"",
            json_escape(git_error)
        ));
    }
    if facts.skipped_paths > 0 {
        config_fields.push(format!("    \"skipped_paths\": {}", facts.skipped_paths));
    }
    if facts.submodule_paths > 0 {
        config_fields.push(format!(
            "    \"submodule_paths\": {}",
            facts.submodule_paths
        ));
    }
    if facts.reparse_skipped_paths > 0 {
        config_fields.push(format!(
            "    \"reparse_skipped_paths\": {}",
            facts.reparse_skipped_paths
        ));
    }
    for (index, field) in config_fields.iter().enumerate() {
        if index > 0 {
            out.push_str(",\n");
        }
        out.push_str(field);
    }
    out.push_str("\n  },\n");
    out.push_str("  \"scanner\": {\n");
    out.push_str(&format!(
        "    \"completeness\": \"{}\",\n    \"rust\": {{\n      \"files_considered\": {},\n      \"files_scanned\": {},\n      \"files_skipped\": {},\n      \"files_with_parse_errors\": {},\n      \"skipped_by_reason\": {{\n        \"read_failed_or_unsupported\": {}\n      }}\n    }}\n  }},\n",
        json_escape(facts.rust_scanner_completeness),
        facts.rust_files_considered,
        facts.rust_files_scanned,
        facts.rust_files_skipped,
        facts.rust_files_with_parse_errors,
        facts.rust_files_skipped_by_read_or_unsupported
    ));
    append_file_family_doctor_json(facts, &mut out);
    out.push_str(",\n");
    append_federation_doctor_json(facts, &mut out);
    append_doctor_evidence_repair_queues_json(facts, &mut out);
    out.push_str("\n}\n");
    out
}

fn append_file_family_doctor_json(facts: DoctorReport<'_>, out: &mut String) {
    out.push_str("  \"file_families\": {\n    \"configured\": [\n");
    for (index, rule) in facts.file_family_rules.iter().enumerate() {
        if index > 0 {
            out.push_str(",\n");
        }
        out.push_str(&format!(
            "      {{\n        \"id\": \"{}\",\n        \"family\": \"{}\",\n        \"glob\": \"{}\",\n        \"matched_files\": {}\n      }}",
            json_escape(rule.id),
            json_escape(rule.family),
            json_escape(rule.glob),
            rule.matched_files
        ));
    }
    out.push_str("\n    ],\n    \"conflicts\": [\n");
    for (index, conflict) in facts.file_family_conflicts.iter().enumerate() {
        if index > 0 {
            out.push_str(",\n");
        }
        out.push_str(&format!(
            "      {{\n        \"path\": \"{}\",\n        \"rule_ids\": [",
            json_escape(conflict.path)
        ));
        for (id_index, id) in conflict.rule_ids.iter().enumerate() {
            if id_index > 0 {
                out.push_str(", ");
            }
            out.push_str(&format!("\"{}\"", json_escape(id)));
        }
        out.push_str("],\n        \"families\": [");
        for (family_index, family) in conflict.families.iter().enumerate() {
            if family_index > 0 {
                out.push_str(", ");
            }
            out.push_str(&format!("\"{}\"", json_escape(family)));
        }
        out.push_str("]\n      }");
    }
    out.push_str("\n    ]\n  }");
}

fn append_federation_doctor_json(facts: DoctorReport<'_>, out: &mut String) {
    out.push_str("  \"federation\": {\n");
    out.push_str(&format!(
        "    \"found\": {},\n",
        bool_json(facts.federation_config_found)
    ));
    out.push_str(&format!(
        "    \"path\": {},\n",
        option_json(facts.federation_config_path)
    ));
    if let Some(provenance) = federation_config_provenance(facts) {
        out.push_str(&format!(
            "    \"provenance\": \"{}\",\n",
            json_escape(provenance)
        ));
    }
    out.push_str(&format!(
        "    \"valid\": {}",
        option_bool_json(facts.federation_config_valid)
    ));
    if let Some(ledgers) = facts.configured_ledgers {
        out.push_str(",\n    \"configured_ledgers\": [\n");
        for (index, ledger) in ledgers.iter().enumerate() {
            if index > 0 {
                out.push_str(",\n");
            }
            out.push_str("      {\n");
            out.push_str(&format!(
                "        \"id\": \"{}\",\n",
                json_escape(ledger.id)
            ));
            out.push_str(&format!(
                "        \"path\": \"{}\",\n",
                json_escape(ledger.path)
            ));
            out.push_str(&format!(
                "        \"dialect\": \"{}\",\n",
                json_escape(ledger.dialect)
            ));
            out.push_str(&format!(
                "        \"role\": \"{}\",\n",
                json_escape(ledger.role)
            ));
            out.push_str(&format!(
                "        \"mode\": \"{}\",\n",
                json_escape(ledger.mode)
            ));
            out.push_str(&format!("        \"priority\": {}", ledger.priority));
            if !ledger.lanes.is_empty() {
                out.push_str(",\n        \"lanes\": [");
                for (lane_index, lane) in ledger.lanes.iter().enumerate() {
                    if lane_index > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&format!("\"{}\"", json_escape(lane)));
                }
                out.push(']');
            }
            if let Some(mirrors) = ledger.mirrors {
                out.push_str(&format!(
                    ",\n        \"mirrors\": \"{}\"",
                    json_escape(mirrors)
                ));
            }
            out.push_str("\n      }");
        }
        out.push_str("\n    ]");
    }
    if let Some(diagnostics) = facts.federation_diagnostics {
        out.push_str(",\n    \"diagnostics\": [\n");
        for (index, diagnostic) in diagnostics.iter().enumerate() {
            if index > 0 {
                out.push_str(",\n");
            }
            out.push_str("      {\n");
            out.push_str(&format!(
                "        \"kind\": \"{}\",\n",
                json_escape(diagnostic.kind)
            ));
            out.push_str(&format!(
                "        \"message\": \"{}\",\n",
                json_escape(diagnostic.message)
            ));
            out.push_str("        \"ledger_ids\": [");
            for (id_index, id) in diagnostic.ledger_ids.iter().enumerate() {
                if id_index > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format!("\"{}\"", json_escape(id)));
            }
            out.push_str("]\n      }");
        }
        out.push_str("\n    ]");
    }
    if let Some(divergences) = facts.federation_divergences {
        out.push_str(",\n    \"divergences\": [\n");
        for (index, divergence) in divergences.iter().enumerate() {
            if index > 0 {
                out.push_str(",\n");
            }
            out.push_str("      {\n");
            out.push_str(&format!(
                "        \"kind\": \"{}\",\n",
                json_escape(divergence.kind)
            ));
            out.push_str(&format!(
                "        \"message\": \"{}\",\n",
                json_escape(divergence.message)
            ));
            out.push_str("        \"ledger_ids\": [");
            for (id_index, id) in divergence.ledger_ids.iter().enumerate() {
                if id_index > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format!("\"{}\"", json_escape(id)));
            }
            out.push_str("]\n      }");
        }
        out.push_str("\n    ]");
    }
    out.push_str("\n  }");
}

fn federation_config_provenance(facts: DoctorReport<'_>) -> Option<&'static str> {
    if !facts.federation_config_found {
        return None;
    }
    match facts.federation_config_path {
        Some(".allow/config.toml") => Some("fixed_allow_config"),
        Some(_) | None => Some("unknown"),
    }
}

fn federation_status_label(valid: Option<bool>) -> &'static str {
    match valid {
        Some(true) => "valid",
        Some(false) => "invalid",
        None => "not checked",
    }
}

fn append_doctor_evidence_repair_queues_json(facts: DoctorReport<'_>, out: &mut String) {
    let queues = doctor_evidence_repair_queues(facts);
    // #1858: always emit the array (even when empty) so downstream consumers
    // can distinguish "feature off" from "zero count" without per-artifact
    // special-casing. Receipt and report already do this; doctor now matches.
    out.push_str(",\n  \"evidence_repair_queues\": [\n");
    for (index, queue) in queues.iter().enumerate() {
        if index > 0 {
            out.push_str(",\n");
        }
        out.push_str("    {\n");
        push_evidence_repair_queue_json_fields(out, queue, "      ");
        out.push_str("    }");
    }
    out.push_str("\n  ]");
}

fn doctor_evidence_repair_queues(facts: DoctorReport<'_>) -> Vec<EvidenceRepairQueue> {
    evidence_repair_queues_from_counts(
        facts.broken_evidence_links.unwrap_or(0),
        0,
        facts.weak_evidence_references.unwrap_or(0),
        0,
    )
}

fn doctor_inventory_suffix(facts: DoctorReport<'_>) -> String {
    let mut suffix = format!("; files scanned: {}", facts.files_scanned);
    suffix.push_str(&format!("; completeness: {}", facts.inventory_completeness));
    suffix
}

fn config_status_label(valid: Option<bool>) -> &'static str {
    match valid {
        Some(true) => "valid",
        Some(false) => "invalid",
        None => "not checked",
    }
}

fn config_status_diagnostic_suffix(valid: Option<bool>, diagnostic: Option<&str>) -> String {
    match (valid, diagnostic) {
        (Some(false), Some(diagnostic)) => format!(": {}", sanitize_terminal_text(diagnostic)),
        _ => String::new(),
    }
}

fn option_bool_json(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "true",
        Some(false) => "false",
        None => "null",
    }
}

fn push_optional_string_field(fields: &mut Vec<String>, name: &str, value: Option<&str>) {
    if let Some(value) = value {
        fields.push(format!("    \"{name}\": \"{}\"", json_escape(value)));
    }
}

fn scoped_command(facts: DoctorReport<'_>, command: &[&str]) -> Option<String> {
    // These paths are display strings. A replacement character may stand
    // for bytes that cannot be reconstructed as an executable argument.
    let root = facts.source_tree_root;
    if root.is_empty() || root.contains(char::REPLACEMENT_CHARACTER) {
        return None;
    }
    let mut args = command
        .iter()
        .map(|arg| (*arg).to_string())
        .collect::<Vec<_>>();
    if let Some(path) = facts.config_path {
        if path.contains(char::REPLACEMENT_CHARACTER) {
            return None;
        }
        crate::push_option_value(&mut args, "--config", path);
    }
    crate::push_option_value(&mut args, "--root", root);
    crate::try_render_argv_for_display("cargo-allow", &args).ok()
}
