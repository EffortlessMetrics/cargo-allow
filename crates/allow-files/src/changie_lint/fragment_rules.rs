//! Persisted-fragment validation against the compiled effective contract
//! (#3620). Fragment semantics consume the contract only — never the
//! raw configuration — so the contract is the single rule authority and
//! #3613 can project it without another evaluator.

use super::compiled_contract::{
    ChangieCompiledFragmentContractV1, ChoiceType, CompiledChoice, CompiledKind, active_choices,
};
use super::{
    ChangieAction, ChangieCandidateEntry, ChangieDiagnostic, ChangieExpectedActual,
    ChangieFragmentDocument, ChangieResultClass, ChangieRule,
};
use crate::changie::{ChangieFieldPath, ChangieMapping, ChangieNode, ChangieValue};

/// Upstream measures body and custom string lengths in UTF-8 bytes (Go
/// `len` on a string), not runes. Unicode fixtures pin this choice so a
/// future generation change must be a conscious compatibility update.
pub const BODY_LENGTH_SEMANTICS: &str = "utf8-bytes";

pub(super) fn validate_fragment(
    contract: &ChangieCompiledFragmentContractV1,
    entry: &ChangieCandidateEntry,
    fragment: &ChangieFragmentDocument,
    diagnostics: &mut Vec<ChangieDiagnostic>,
) {
    let root = match fragment.root.as_ref().map(|node| &node.value) {
        Some(ChangieValue::Mapping(mapping)) => mapping,
        Some(_) => {
            diagnostics.push(ChangieDiagnostic {
                rule: ChangieRule::FragmentMalformed,
                result_class: ChangieResultClass::Malformed,
                repo_path: entry.repo_path.clone(),
                field_path: None,
                range: fragment.root.as_ref().map(|n| n.range),
                related_config_ranges: Vec::new(),
                expected_actual: None,
                message: "use a YAML mapping for the fragment".into(),
                actions: Vec::new(),
            });
            return;
        }
        None => return,
    };

    let kind = resolve_kind(contract, entry, root, diagnostics);
    validate_component(contract, entry, root, diagnostics);
    validate_project(contract, entry, root, diagnostics);
    validate_body(contract, kind.as_ref(), entry, root, diagnostics);
    validate_time(
        contract,
        entry,
        root.first("time"),
        &fragment.source,
        diagnostics,
    );
    validate_custom_values(contract, kind.as_ref(), entry, root, diagnostics);
}

fn resolve_kind(
    contract: &ChangieCompiledFragmentContractV1,
    entry: &ChangieCandidateEntry,
    root: &ChangieMapping,
    diagnostics: &mut Vec<ChangieDiagnostic>,
) -> Option<CompiledKind> {
    if contract.kinds.is_empty() {
        // No kinds configured: upstream does not gate on kind, so
        // neither does the static contract.
        return None;
    }
    let kind_node = root.first("kind");
    let related: Vec<_> = contract
        .kinds
        .iter()
        .map(|kind| kind.declaration_range)
        .collect();
    let label = match kind_node.map(|node| &node.value) {
        Some(ChangieValue::String(label)) => Some(label.clone()),
        Some(ChangieValue::EmptyString) | Some(ChangieValue::Null) | None => None,
        Some(other) => {
            diagnostics.push(ChangieDiagnostic {
                rule: ChangieRule::FragmentKindUnknown,
                result_class: ChangieResultClass::Finding,
                repo_path: entry.repo_path.clone(),
                field_path: Some(ChangieFieldPath(vec!["kind".into()])),
                range: kind_node.map(|n| n.range),
                related_config_ranges: related,
                expected_actual: Some(ChangieExpectedActual {
                    expected: "kind string".into(),
                    actual: shape(other).into(),
                }),
                message: "fragment `kind` must be a string".into(),
                actions: vec![ChangieAction::ChooseConfiguredValue],
            });
            return None;
        }
    };
    let Some(label) = label else {
        diagnostics.push(ChangieDiagnostic {
            rule: ChangieRule::FragmentKindMissing,
            result_class: ChangieResultClass::Finding,
            repo_path: entry.repo_path.clone(),
            field_path: Some(ChangieFieldPath(vec!["kind".into()])),
            range: kind_node.map(|node| node.range),
            related_config_ranges: related,
            expected_actual: None,
            message: "fragment `kind` is required".into(),
            actions: if kind_node.is_some() {
                vec![ChangieAction::ChooseConfiguredValue]
            } else {
                vec![ChangieAction::InsertMissingField]
            },
        });
        return None;
    };
    // Kind labels are their own canonical persisted identity in the
    // modeled generation (kinds carry no separate key).
    match contract.kinds.iter().find(|kind| kind.label == label) {
        Some(kind) => Some(kind.clone()),
        None => {
            diagnostics.push(ChangieDiagnostic {
                rule: ChangieRule::FragmentKindUnknown,
                result_class: ChangieResultClass::Finding,
                repo_path: entry.repo_path.clone(),
                field_path: Some(ChangieFieldPath(vec!["kind".into()])),
                range: kind_node.map(|n| n.range),
                related_config_ranges: related,
                expected_actual: Some(ChangieExpectedActual {
                    expected: "a configured kind label".into(),
                    actual: label.clone(),
                }),
                message: format!(
                    "fragment kind `{label}` is not configured; kind-dependent rules do not fall back to global semantics"
                ),
                actions: vec![ChangieAction::ChooseConfiguredValue],
            });
            None
        }
    }
}

fn validate_component(
    contract: &ChangieCompiledFragmentContractV1,
    entry: &ChangieCandidateEntry,
    root: &ChangieMapping,
    diagnostics: &mut Vec<ChangieDiagnostic>,
) {
    if contract.components.is_empty() {
        // No configured components: no hidden repository policy applies.
        return;
    }
    let component = root.first("component");
    match component.map(|n| &n.value) {
        None | Some(ChangieValue::Null) => diagnostics.push(ChangieDiagnostic {
            rule: ChangieRule::FragmentComponentMissing,
            result_class: ChangieResultClass::Finding,
            repo_path: entry.repo_path.clone(),
            field_path: Some(ChangieFieldPath(vec!["component".into()])),
            range: component.map(|n| n.range),
            related_config_ranges: Vec::new(),
            expected_actual: None,
            message: "fragment `component` is required while components are configured".into(),
            actions: vec![ChangieAction::ChooseConfiguredValue],
        }),
        Some(ChangieValue::EmptyString) => diagnostics.push(ChangieDiagnostic {
            rule: ChangieRule::FragmentComponentMissing,
            result_class: ChangieResultClass::Finding,
            repo_path: entry.repo_path.clone(),
            field_path: Some(ChangieFieldPath(vec!["component".into()])),
            range: component.map(|n| n.range),
            related_config_ranges: Vec::new(),
            expected_actual: Some(ChangieExpectedActual {
                expected: "non-empty component".into(),
                actual: "empty".into(),
            }),
            message: "fragment `component` is authored empty".into(),
            actions: vec![ChangieAction::ChooseConfiguredValue],
        }),
        Some(ChangieValue::String(value)) => {
            if !contract.components.contains(value) {
                diagnostics.push(ChangieDiagnostic {
                    rule: ChangieRule::FragmentComponentUnknown,
                    result_class: ChangieResultClass::Finding,
                    repo_path: entry.repo_path.clone(),
                    field_path: Some(ChangieFieldPath(vec!["component".into()])),
                    range: component.map(|n| n.range),
                    related_config_ranges: Vec::new(),
                    expected_actual: Some(ChangieExpectedActual {
                        expected: "a configured component".into(),
                        actual: value.clone(),
                    }),
                    message: format!("fragment component `{value}` is not configured"),
                    actions: vec![ChangieAction::ChooseConfiguredValue],
                });
            }
        }
        Some(other) => diagnostics.push(ChangieDiagnostic {
            rule: ChangieRule::FragmentComponentUnknown,
            result_class: ChangieResultClass::Finding,
            repo_path: entry.repo_path.clone(),
            field_path: Some(ChangieFieldPath(vec!["component".into()])),
            range: component.map(|n| n.range),
            related_config_ranges: Vec::new(),
            expected_actual: Some(ChangieExpectedActual {
                expected: "component string".into(),
                actual: shape(other).into(),
            }),
            message: "fragment `component` must be a string".into(),
            actions: vec![ChangieAction::ChooseConfiguredValue],
        }),
    }
}

fn validate_project(
    contract: &ChangieCompiledFragmentContractV1,
    entry: &ChangieCandidateEntry,
    root: &ChangieMapping,
    diagnostics: &mut Vec<ChangieDiagnostic>,
) {
    if contract.projects.is_empty() {
        return;
    }
    let project = root.first("project");
    let related: Vec<_> = contract
        .projects
        .iter()
        .map(|project| project.declaration_range)
        .collect();
    match project.map(|n| &n.value) {
        None | Some(ChangieValue::Null) => diagnostics.push(ChangieDiagnostic {
            rule: ChangieRule::FragmentProjectMissing,
            result_class: ChangieResultClass::Finding,
            repo_path: entry.repo_path.clone(),
            field_path: Some(ChangieFieldPath(vec!["project".into()])),
            range: project.map(|n| n.range),
            related_config_ranges: related,
            expected_actual: None,
            message: "fragment `project` is required while projects are configured".into(),
            actions: vec![ChangieAction::ChooseConfiguredValue],
        }),
        Some(ChangieValue::String(value)) => {
            if contract.projects.iter().any(|p| p.key == *value) {
                return;
            }
            // Canonical identity law: `changie new` may accept a label,
            // but persisted fragments carry the canonical key. A label
            // match is a source-located finding with a canonicalization
            // action — never a silent normalization.
            if let Some(declared) = contract
                .projects
                .iter()
                .find(|p| p.label.as_deref() == Some(value.as_str()))
            {
                diagnostics.push(ChangieDiagnostic {
                    rule: ChangieRule::FragmentProjectNotCanonical,
                    result_class: ChangieResultClass::Finding,
                    repo_path: entry.repo_path.clone(),
                    field_path: Some(ChangieFieldPath(vec!["project".into()])),
                    range: project.map(|n| n.range),
                    related_config_ranges: vec![declared.declaration_range],
                    expected_actual: Some(ChangieExpectedActual {
                        expected: declared.key.clone(),
                        actual: value.clone(),
                    }),
                    message: format!(
                        "fragment `project` carries the label `{value}`; persisted fragments use the canonical key `{}`",
                        declared.key
                    ),
                    actions: vec![ChangieAction::CanonicalizeConfiguredValue],
                });
                return;
            }
            diagnostics.push(ChangieDiagnostic {
                rule: ChangieRule::FragmentProjectUnknown,
                result_class: ChangieResultClass::Finding,
                repo_path: entry.repo_path.clone(),
                field_path: Some(ChangieFieldPath(vec!["project".into()])),
                range: project.map(|n| n.range),
                related_config_ranges: related,
                expected_actual: Some(ChangieExpectedActual {
                    expected: "a configured project key".into(),
                    actual: value.clone(),
                }),
                message: format!(
                    "fragment project `{value}` does not match a configured project key"
                ),
                actions: vec![ChangieAction::ChooseConfiguredValue],
            });
        }
        Some(other) => diagnostics.push(ChangieDiagnostic {
            rule: ChangieRule::FragmentProjectUnknown,
            result_class: ChangieResultClass::Finding,
            repo_path: entry.repo_path.clone(),
            field_path: Some(ChangieFieldPath(vec!["project".into()])),
            range: project.map(|n| n.range),
            related_config_ranges: related,
            expected_actual: Some(ChangieExpectedActual {
                expected: "project string".into(),
                actual: shape(other).into(),
            }),
            message: "fragment `project` must be a string".into(),
            actions: vec![ChangieAction::ChooseConfiguredValue],
        }),
    }
}

fn validate_body(
    contract: &ChangieCompiledFragmentContractV1,
    kind: Option<&CompiledKind>,
    entry: &ChangieCandidateEntry,
    root: &ChangieMapping,
    diagnostics: &mut Vec<ChangieDiagnostic>,
) {
    if kind.is_some_and(|kind| kind.skip_body) {
        return;
    }
    let body = root.first("body");
    let text = match body.map(|n| &n.value) {
        None | Some(ChangieValue::Null) => {
            diagnostics.push(ChangieDiagnostic {
                rule: ChangieRule::FragmentBodyMissing,
                result_class: ChangieResultClass::Finding,
                repo_path: entry.repo_path.clone(),
                field_path: Some(ChangieFieldPath(vec!["body".into()])),
                range: body.map(|n| n.range),
                related_config_ranges: Vec::new(),
                expected_actual: None,
                message: "fragment `body` requires a non-empty string".into(),
                actions: insert_if_absent(body),
            });
            return;
        }
        Some(ChangieValue::EmptyString) => {
            diagnostics.push(ChangieDiagnostic {
                rule: ChangieRule::FragmentBodyMissing,
                result_class: ChangieResultClass::Finding,
                repo_path: entry.repo_path.clone(),
                field_path: Some(ChangieFieldPath(vec!["body".into()])),
                range: body.map(|n| n.range),
                related_config_ranges: Vec::new(),
                expected_actual: Some(ChangieExpectedActual {
                    expected: "non-empty body".into(),
                    actual: "empty".into(),
                }),
                message: "fragment `body` is authored empty".into(),
                actions: Vec::new(),
            });
            return;
        }
        Some(ChangieValue::String(text)) if text.trim().is_empty() => {
            diagnostics.push(ChangieDiagnostic {
                rule: ChangieRule::FragmentBodyMissing,
                result_class: ChangieResultClass::Finding,
                repo_path: entry.repo_path.clone(),
                field_path: Some(ChangieFieldPath(vec!["body".into()])),
                range: body.map(|n| n.range),
                related_config_ranges: Vec::new(),
                expected_actual: Some(ChangieExpectedActual {
                    expected: "non-whitespace body".into(),
                    actual: "whitespace-only".into(),
                }),
                message: "fragment `body` is authored whitespace-only".into(),
                actions: Vec::new(),
            });
            return;
        }
        Some(ChangieValue::String(text)) => text,
        Some(other) => {
            diagnostics.push(ChangieDiagnostic {
                rule: ChangieRule::FragmentBodyWrongType,
                result_class: ChangieResultClass::Finding,
                repo_path: entry.repo_path.clone(),
                field_path: Some(ChangieFieldPath(vec!["body".into()])),
                range: body.map(|n| n.range),
                related_config_ranges: Vec::new(),
                expected_actual: Some(ChangieExpectedActual {
                    expected: "body string".into(),
                    actual: shape(other).into(),
                }),
                message: "fragment `body` must be a string".into(),
                actions: Vec::new(),
            });
            return;
        }
    };
    let length = text.len();
    if let Some(min) = contract.body.min_length
        && length < min
    {
        diagnostics.push(ChangieDiagnostic {
            rule: ChangieRule::FragmentBodyTooShort,
            result_class: ChangieResultClass::Finding,
            repo_path: entry.repo_path.clone(),
            field_path: Some(ChangieFieldPath(vec!["body".into()])),
            range: body.map(|n| n.range),
            related_config_ranges: Vec::new(),
            expected_actual: Some(ChangieExpectedActual {
                expected: format!("at least {min} {BODY_LENGTH_SEMANTICS}"),
                actual: format!("{length}"),
            }),
            message: format!(
                "fragment body is {length} {BODY_LENGTH_SEMANTICS}; the configured minimum is {min}"
            ),
            actions: vec![ChangieAction::OpenRelatedConfigValue],
        });
    }
    if let Some(max) = contract.body.max_length
        && length > max
    {
        diagnostics.push(ChangieDiagnostic {
            rule: ChangieRule::FragmentBodyTooLong,
            result_class: ChangieResultClass::Finding,
            repo_path: entry.repo_path.clone(),
            field_path: Some(ChangieFieldPath(vec!["body".into()])),
            range: body.map(|n| n.range),
            related_config_ranges: Vec::new(),
            expected_actual: Some(ChangieExpectedActual {
                expected: format!("at most {max} {BODY_LENGTH_SEMANTICS}"),
                actual: format!("{length}"),
            }),
            message: format!(
                "fragment body is {length} {BODY_LENGTH_SEMANTICS}; the configured maximum is {max}"
            ),
            actions: vec![ChangieAction::OpenRelatedConfigValue],
        });
    }
}

/// Null and empty values can violate requirements but already have a key.
/// Offering an insertion in that case would create duplicate YAML fields.
fn insert_if_absent(node: Option<&ChangieNode>) -> Vec<ChangieAction> {
    if node.is_none() {
        vec![ChangieAction::InsertMissingField]
    } else {
        Vec::new()
    }
}

/// An explicit format requires a timestamp. In either mode validate any
/// supplied value instead of dropping the field from the analysis.
fn validate_time(
    contract: &ChangieCompiledFragmentContractV1,
    entry: &ChangieCandidateEntry,
    time: Option<&ChangieNode>,
    source: &crate::changie::ChangieSourceDocument,
    diagnostics: &mut Vec<ChangieDiagnostic>,
) {
    let tag = time.and_then(|node| source.scalar_tag(node));
    let value = time.map(|n| &n.value);
    let null = match (tag, value) {
        (None | Some("tag:yaml.org,2002:null"), Some(ChangieValue::Null)) => true,
        (Some("tag:yaml.org,2002:null"), Some(ChangieValue::EmptyString)) => true,
        (Some("tag:yaml.org,2002:null"), Some(ChangieValue::String(s))) => {
            matches!(s.as_str(), "~" | "null" | "Null" | "NULL")
        }
        _ => false,
    };
    let Some(value) = value.filter(|_| !null) else {
        let Some(time_format) = &contract.time_format else {
            return;
        };
        diagnostics.push(ChangieDiagnostic {
            rule: ChangieRule::FragmentTimeMissing,
            result_class: ChangieResultClass::Finding,
            repo_path: entry.repo_path.clone(),
            field_path: Some(ChangieFieldPath(vec!["time".into()])),
            range: time.map(|n| n.range),
            related_config_ranges: Vec::new(),
            expected_actual: None,
            message: format!(
                "fragment `time` is required while timeFormat `{time_format}` is configured"
            ),
            actions: insert_if_absent(time),
        });
        return;
    };
    let ChangieValue::String(authored) = value else {
        diagnostics.push(ChangieDiagnostic {
            rule: ChangieRule::FragmentTimeInvalid,
            result_class: ChangieResultClass::Finding,
            repo_path: entry.repo_path.clone(),
            field_path: Some(ChangieFieldPath(vec!["time".into()])),
            range: time.map(|n| n.range),
            related_config_ranges: Vec::new(),
            expected_actual: Some(ChangieExpectedActual {
                expected: "timestamp string".into(),
                actual: shape(value).into(),
            }),
            message: "use a timestamp string for `time`, for example 2026-12-15T12:00:00Z".into(),
            actions: Vec::new(),
        });
        return;
    };
    // An explicit timestamp can be quoted. Conversely, an explicit
    // string never receives the YAML loader's implicit date conversion.
    let yaml_timestamp = match tag {
        Some("tag:yaml.org,2002:timestamp") => true,
        Some(_) => false,
        None => time
            .and_then(|node| source.bytes().get(node.range.start.index))
            .is_some_and(u8::is_ascii_digit),
    };
    let syntax = if contract.time_format.is_some() {
        TimestampSyntax::Configured
    } else if yaml_timestamp {
        TimestampSyntax::Yaml
    } else {
        TimestampSyntax::String
    };
    let valid = match tag.and_then(|s| s.strip_prefix("tag:yaml.org,2002:")) {
        Some("null" | "int" | "float" | "bool") => false,
        // yaml.v3 decodes binary scalars before calling time.Time.UnmarshalText.
        // The decoded text does not go through YAML's implicit date resolver.
        Some("binary") => binary_time_text(authored).is_some_and(|s| timestamp_shaped(&s, syntax)),
        _ => timestamp_shaped(authored, syntax),
    };
    if !valid {
        let expected = if syntax == TimestampSyntax::Yaml {
            "Changie timestamp or YAML date"
        } else {
            "RFC3339-shaped timestamp"
        };
        diagnostics.push(ChangieDiagnostic {
            rule: ChangieRule::FragmentTimeInvalid,
            result_class: ChangieResultClass::Finding,
            repo_path: entry.repo_path.clone(),
            field_path: Some(ChangieFieldPath(vec!["time".into()])),
            range: time.map(|n| n.range),
            related_config_ranges: Vec::new(),
            expected_actual: Some(ChangieExpectedActual {
                expected: expected.into(),
                actual: authored.clone(),
            }),
            message: format!(
                "expected {expected} for fragment `time`, for example 2026-12-15T12:00:00Z"
            ),
            actions: Vec::new(),
        });
    }
}

/// Decode the standard padded Base64 form used by yaml.v3. Like Go's
/// StdEncoding, ignore CR/LF in block scalars and require padding only
/// in the last quartet. Only UTF-8 text can be a timestamp.
fn binary_time_text(value: &str) -> Option<String> {
    fn sextet(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut bytes = value.bytes().filter(|b| !matches!(b, b'\r' | b'\n'));
    let mut text = Vec::with_capacity(value.len() / 4 * 3);
    while let Some(first) = bytes.next() {
        let (a, b) = (sextet(first)?, sextet(bytes.next()?)?);
        let (third, fourth) = (bytes.next()?, bytes.next()?);
        text.push((a << 2) | (b >> 4));
        if fourth == b'=' && bytes.next().is_some() {
            return None;
        }
        if (third, fourth) == (b'=', b'=') {
            break;
        }
        let c = sextet(third)?;
        text.push((b << 4) | (c >> 2));
        if fourth == b'=' {
            break;
        }
        text.push((c << 6) | sextet(fourth)?);
    }
    String::from_utf8(text).ok()
}

/// Lexical subset for schema clients. Component ranges and leap years
/// stay with the sensor. Plain YAML dates and local date/times are also
/// loadable without a configured format in the pinned Changie generation.
pub(super) const OPTIONAL_TIME_PATTERN: &str = concat!(
    "^[0-9]{4}-[0-9]{1,2}-[0-9]{1,2}(",
    "[Tt][0-9]{1,2}:[0-9]{1,2}:[0-9]{1,2}([.,][0-9]+)?(Z|[+-][0-9]{2}:[0-9]{2})",
    "| +[0-9]{1,2}:[0-9]{1,2}:[0-9]{1,2}([.,][0-9]+)?)?$"
);

fn component(text: &str, padded: bool) -> Option<u32> {
    if (text.len() == 2 || (!padded && text.len() == 1)) && text.bytes().all(|b| b.is_ascii_digit())
    {
        text.parse().ok()
    } else {
        None
    }
}

fn valid_date(date: &str, padded: bool) -> bool {
    let Some((year, tail)) = date.split_once('-') else {
        return false;
    };
    let Some((month, day)) = tail.split_once('-') else {
        return false;
    };
    if year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let Ok(year) = year.parse::<u32>() else {
        return false;
    };
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let last = match component(month, padded) {
        Some(2) if leap => 29,
        Some(2) => 28,
        Some(4 | 6 | 9 | 11) => 30,
        Some(1..=12) => 31,
        _ => return false,
    };
    component(day, padded).is_some_and(|day| (1..=last).contains(&day))
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum TimestampSyntax {
    Configured,
    Yaml,
    String,
}

fn without_zone(value: &str, syntax: TimestampSyntax) -> Option<&str> {
    if let Some(clock) = value.strip_suffix('Z') {
        return Some(clock);
    }
    if syntax == TimestampSyntax::Configured
        && let Some(clock) = value.strip_suffix('z')
    {
        return Some(clock);
    }
    let (clock, offset) = value.split_once(['+', '-'])?;
    let (hour, minute) = offset.split_once(':')?;
    // Go 1.25's time.Parse accepts both upper bounds inclusively. Keep
    // the narrower RFC 3339 profile for an explicitly configured format.
    let (max_hour, max_minute) = match syntax {
        TimestampSyntax::Configured => (23, 59),
        TimestampSyntax::Yaml | TimestampSyntax::String => (24, 60),
    };
    (component(hour, true)? <= max_hour && component(minute, true)? <= max_minute).then_some(clock)
}

/// Static shapes only. No host clock, locale, time-zone conversion, or
/// evaluation of Go layouts. Retain the existing configured RFC3339
/// profile, including a space separator and leap seconds.
fn timestamp_shaped(text: &str, syntax: TimestampSyntax) -> bool {
    let plain = syntax == TimestampSyntax::Yaml;
    let configured = syntax == TimestampSyntax::Configured;
    let Some((date, value)) = text.split_once(['T', 't', ' ']) else {
        return plain && valid_date(text, false);
    };
    let separator = text.as_bytes().get(date.len());
    if !valid_date(date, !plain) || (syntax == TimestampSyntax::String && separator != Some(&b'T'))
    {
        return false;
    }
    let clock = if plain && separator == Some(&b' ') {
        // The YAML loader's local-time layout treats runs of ASCII spaces as one.
        value.trim_start_matches(' ')
    } else if let Some(clock) = without_zone(value, syntax) {
        clock
    } else {
        return false;
    };
    let whole = if let Some((whole, fraction)) = clock.split_once(['.', ',']) {
        if (configured && clock.contains(','))
            || fraction.is_empty()
            || !fraction.bytes().all(|b| b.is_ascii_digit())
        {
            return false;
        }
        whole
    } else {
        clock
    };
    let Some((hour, tail)) = whole.split_once(':') else {
        return false;
    };
    let Some((minute, second)) = tail.split_once(':') else {
        return false;
    };
    component(hour, configured).is_some_and(|n| n < 24)
        && component(minute, !plain).is_some_and(|n| n < 60)
        && component(second, !plain).is_some_and(|n| n < 60 || (configured && n == 60))
}

fn validate_custom_values(
    contract: &ChangieCompiledFragmentContractV1,
    kind: Option<&CompiledKind>,
    entry: &ChangieCandidateEntry,
    root: &ChangieMapping,
    diagnostics: &mut Vec<ChangieDiagnostic>,
) {
    let choices: Vec<&CompiledChoice> = match kind.map(|kind| kind.label.as_str()) {
        Some(label) => active_choices(contract, label),
        None => contract
            .choices
            .iter()
            .filter(|choice| choice.scope.is_global())
            .collect(),
    };
    let authored = root.first("custom").map(|n| &n.value);
    let authored_mapping = match authored {
        Some(ChangieValue::Mapping(mapping)) => Some(mapping),
        Some(ChangieValue::Null) | None => None,
        Some(_) => {
            diagnostics.push(ChangieDiagnostic {
                rule: ChangieRule::FragmentCustomWrongType,
                result_class: ChangieResultClass::Finding,
                repo_path: entry.repo_path.clone(),
                field_path: Some(ChangieFieldPath(vec!["custom".into()])),
                range: root.first("custom").map(|n| n.range),
                related_config_ranges: choices.iter().map(|c| c.declaration_range).collect(),
                expected_actual: None,
                message: "fragment `custom` must be a mapping of choice values".into(),
                actions: vec![ChangieAction::OpenRelatedConfigValue],
            });
            return;
        }
    };
    for choice in &choices {
        let value = authored_mapping.and_then(|mapping| mapping.first(&choice.key));
        let present = value.is_some()
            && !matches!(
                value.map(|n| &n.value),
                Some(ChangieValue::Null) | Some(ChangieValue::EmptyString)
            );
        if !present {
            if !choice.optional {
                diagnostics.push(ChangieDiagnostic {
                    rule: ChangieRule::FragmentCustomMissing,
                    result_class: ChangieResultClass::Finding,
                    repo_path: entry.repo_path.clone(),
                    field_path: Some(ChangieFieldPath(vec!["custom".into(), choice.key.clone()])),
                    range: value.map(|n| n.range),
                    related_config_ranges: vec![choice.declaration_range],
                    expected_actual: None,
                    message: format!("required custom choice `{}` is absent or empty", choice.key),
                    actions: insert_if_absent(value),
                });
            }
            continue;
        }
        let value = value.unwrap_or_else(|| std::panic::panic_any("checked above"));
        match choice.choice_type {
            ChoiceType::Int => validate_int_choice(choice, value, entry, diagnostics),
            ChoiceType::Enum => validate_enum_choice(choice, value, entry, diagnostics),
            ChoiceType::String | ChoiceType::Block => {
                validate_string_choice(choice, value, entry, diagnostics)
            }
        }
    }
    // Unconfigured custom keys stay visible rather than disappearing.
    // Post-generated keys are, by construction, never required authored
    // input: only configured choices are required, and any other key is
    // reported here instead of being demanded.
    if let Some(mapping) = authored_mapping {
        for authored_entry in &mapping.entries {
            if !choices
                .iter()
                .any(|choice| choice.key == authored_entry.key)
            {
                diagnostics.push(ChangieDiagnostic {
                    rule: ChangieRule::FragmentCustomUnconfigured,
                    result_class: ChangieResultClass::Finding,
                    repo_path: entry.repo_path.clone(),
                    field_path: Some(ChangieFieldPath(vec![
                        "custom".into(),
                        authored_entry.key.clone(),
                    ])),
                    range: Some(authored_entry.key_range),
                    related_config_ranges: choices.iter().map(|c| c.declaration_range).collect(),
                    expected_actual: None,
                    message: format!(
                        "custom key `{}` is not an active configured choice for this kind",
                        authored_entry.key
                    ),
                    actions: vec![ChangieAction::ShowStaticVersusRenderLimitation],
                });
            }
        }
    }
}

fn validate_int_choice(
    choice: &CompiledChoice,
    value: &ChangieNode,
    entry: &ChangieCandidateEntry,
    diagnostics: &mut Vec<ChangieDiagnostic>,
) {
    // Changie persists custom values as strings, including integer
    // choices: an authored YAML integer is accepted, and a string-valued
    // integer must parse as base-10 — neither shape is required over
    // the other.
    let parsed: Option<i64> = match &value.value {
        ChangieValue::Integer(number) => Some(*number),
        ChangieValue::String(text) => text.parse::<i64>().ok(),
        _ => None,
    };
    let Some(number) = parsed else {
        diagnostics.push(ChangieDiagnostic {
            rule: ChangieRule::FragmentCustomWrongType,
            result_class: ChangieResultClass::Finding,
            repo_path: entry.repo_path.clone(),
            field_path: Some(ChangieFieldPath(vec!["custom".into(), choice.key.clone()])),
            range: Some(value.range),
            related_config_ranges: vec![choice.declaration_range],
            expected_actual: Some(ChangieExpectedActual {
                expected: "parseable base-10 signed integer".into(),
                actual: scalar_text(&value.value),
            }),
            message: format!(
                "custom choice `{}` is not a parseable base-10 integer",
                choice.key
            ),
            actions: vec![ChangieAction::OpenRelatedConfigValue],
        });
        return;
    };
    for (bound, which) in [(choice.min_int, "minimum"), (choice.max_int, "maximum")] {
        if let Some(bound) = bound {
            let violated = if which == "minimum" {
                number < bound
            } else {
                number > bound
            };
            if violated {
                let mut diagnostic = out_of_range(choice, value, number, bound, which);
                diagnostic.repo_path = entry.repo_path.clone();
                diagnostics.push(diagnostic);
            }
        }
    }
}

fn out_of_range(
    choice: &CompiledChoice,
    value: &ChangieNode,
    number: i64,
    bound: i64,
    which: &str,
) -> ChangieDiagnostic {
    ChangieDiagnostic {
        rule: ChangieRule::FragmentCustomOutOfRange,
        result_class: ChangieResultClass::Finding,
        repo_path: String::new(),
        field_path: Some(ChangieFieldPath(vec!["custom".into(), choice.key.clone()])),
        range: Some(value.range),
        related_config_ranges: vec![choice.declaration_range],
        expected_actual: Some(ChangieExpectedActual {
            expected: format!("{which} {bound}"),
            actual: number.to_string(),
        }),
        message: format!(
            "custom choice `{}` value {number} violates the configured {which} {bound}",
            choice.key
        ),
        actions: vec![ChangieAction::OpenRelatedConfigValue],
    }
}

fn validate_enum_choice(
    choice: &CompiledChoice,
    value: &ChangieNode,
    entry: &ChangieCandidateEntry,
    diagnostics: &mut Vec<ChangieDiagnostic>,
) {
    if let ChangieValue::String(text) = &value.value {
        // Enum comparison is exact in the modeled generation: no case
        // folding.
        if !choice.enum_options.contains(text) {
            diagnostics.push(ChangieDiagnostic {
                rule: ChangieRule::FragmentCustomUnknownValue,
                result_class: ChangieResultClass::Finding,
                repo_path: entry.repo_path.clone(),
                field_path: Some(ChangieFieldPath(vec!["custom".into(), choice.key.clone()])),
                range: Some(value.range),
                related_config_ranges: vec![choice.declaration_range],
                expected_actual: Some(ChangieExpectedActual {
                    expected: format!("one of {}", choice.enum_options.join(" | ")),
                    actual: text.clone(),
                }),
                message: format!(
                    "custom choice `{}` value `{text}` is not a configured option",
                    choice.key
                ),
                actions: vec![ChangieAction::ChooseConfiguredValue],
            });
        }
        return;
    }
    diagnostics.push(ChangieDiagnostic {
        rule: ChangieRule::FragmentCustomWrongType,
        result_class: ChangieResultClass::Finding,
        repo_path: entry.repo_path.clone(),
        field_path: Some(ChangieFieldPath(vec!["custom".into(), choice.key.clone()])),
        range: Some(value.range),
        related_config_ranges: vec![choice.declaration_range],
        expected_actual: Some(ChangieExpectedActual {
            expected: "enum option string".into(),
            actual: shape(&value.value).into(),
        }),
        message: format!("custom choice `{}` must be a string option", choice.key),
        actions: vec![ChangieAction::ChooseConfiguredValue],
    });
}

fn validate_string_choice(
    choice: &CompiledChoice,
    value: &ChangieNode,
    entry: &ChangieCandidateEntry,
    diagnostics: &mut Vec<ChangieDiagnostic>,
) {
    let text = match &value.value {
        ChangieValue::String(text) => text.clone(),
        ChangieValue::EmptyString => String::new(),
        other => {
            diagnostics.push(ChangieDiagnostic {
                rule: ChangieRule::FragmentCustomWrongType,
                result_class: ChangieResultClass::Finding,
                repo_path: entry.repo_path.clone(),
                field_path: Some(ChangieFieldPath(vec!["custom".into(), choice.key.clone()])),
                range: Some(value.range),
                related_config_ranges: vec![choice.declaration_range],
                expected_actual: Some(ChangieExpectedActual {
                    expected: "string".into(),
                    actual: shape(other).into(),
                }),
                message: format!("custom choice `{}` must be a string", choice.key),
                actions: vec![ChangieAction::OpenRelatedConfigValue],
            });
            return;
        }
    };
    let length = text.len();
    for (bound, which) in [
        (choice.min_length, "minimum"),
        (choice.max_length, "maximum"),
    ] {
        if let Some(bound) = bound {
            let violated = if which == "minimum" {
                length < bound
            } else {
                length > bound
            };
            if violated {
                diagnostics.push(ChangieDiagnostic {
                    rule: ChangieRule::FragmentCustomOutOfRange,
                    result_class: ChangieResultClass::Finding,
                    repo_path: entry.repo_path.clone(),
                    field_path: Some(ChangieFieldPath(vec!["custom".into(), choice.key.clone()])),
                    range: Some(value.range),
                    related_config_ranges: vec![choice.declaration_range],
                    expected_actual: Some(ChangieExpectedActual {
                        expected: format!("{which} {bound} {BODY_LENGTH_SEMANTICS}"),
                        actual: format!("{length}"),
                    }),
                    message: format!(
                        "custom choice `{}` is {length} {BODY_LENGTH_SEMANTICS}; the configured {which} is {bound}",
                        choice.key
                    ),
                    actions: vec![ChangieAction::OpenRelatedConfigValue],
                });
            }
        }
    }
}

fn scalar_text(value: &ChangieValue) -> String {
    match value {
        ChangieValue::Boolean(flag) => flag.to_string(),
        ChangieValue::Integer(number) => number.to_string(),
        ChangieValue::String(text) => text.clone(),
        ChangieValue::EmptyString => String::new(),
        ChangieValue::Null => "null".into(),
        other => shape(other).into(),
    }
}

fn shape(value: &ChangieValue) -> &'static str {
    match value {
        ChangieValue::Null => "null",
        ChangieValue::EmptyString => "empty string",
        ChangieValue::String(_) => "string",
        ChangieValue::Integer(_) => "integer",
        ChangieValue::Boolean(_) => "boolean",
        ChangieValue::Sequence(_) => "sequence",
        ChangieValue::Mapping(_) => "mapping",
        ChangieValue::UnsupportedAlias => "alias",
    }
}

#[cfg(test)]
#[path = "fragment_rules_tests.rs"]
mod fragment_rules_tests;
