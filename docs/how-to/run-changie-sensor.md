# Run the Changie static sensor

Use the source candidate for this guide. Published `0.1.11` lacks `changie`.

Run `cargo allow changie lint` to check your [Changie](https://changie.dev/)
configuration and change notes. In a Git checkout it reads saved changes
to **tracked** fragments by default. Check the inspected count before
relying on a clean result. If you just created a note, review and stage
that file, then run `cargo allow changie lint --staged`.

```bash
cargo allow changie lint
cargo allow changie lint --staged
cargo allow changie lint --committed HEAD
cargo allow changie lint --config .changie.yaml
cargo allow changie lint --format json
cargo allow changie lint --format sarif --output target/changie/lint.sarif
```

Use `--staged` to check the Git index or `--committed HEAD` to check
the last commit. Set `--config` to the repository-relative path of
your configuration file.

Both commands use the folder named by `changesDir` and `unreleasedDir`.
For example, `changesDir: notes` with `unreleasedDir: .` selects
`notes/*.yaml`. A path such as `drafts/../notes` selects the same folder.
Keep each setting inside its own parent and choose a folder below the
repository root. A missing, null or empty directory setting produces
a partial lint report with `changie.config.path_invalid` and no fragments
scanned. Use stdout or a JSON report to see which setting to fix. Until
both paths are known, lint refuses YAML output inside the repository.
Schema generation stops and any previous schema can still be on disk.

Save reports and schemas under `target/changie/`. Both commands refuse
`.yaml` and `.yml` outputs inside the selected fragment directory, even
for new files or ignored drafts. This keeps a generated file from
replacing a note or becoming a fragment on the next scan.

For a failing fragment, look for the rule, file position and suggested
action. For example, an unknown kind points to the configured labels.
For an invalid `time`, correct the existing field. If there is no safe
action to suggest, the message explains what needs attention and the
machine-readable actions list is empty.
Human reports show the first related setting and escape control characters
in values and paths so a multiline value cannot add a result line.

JSON and SARIF keep the original diagnostic text.
Both reports include the same `analysisIdentity`, suggested actions and
related settings. Use `diagnostics[].related_config` in JSON or
`runs[].results[].relatedLocations` in SARIF to jump to the declarations.
Lines and Unicode columns start at one. When a source position is unknown,
JSON uses zero and SARIF omits the region. SARIF links encode repository
paths as relative URIs.

Check the exit status even if `results` is empty. An incomplete scan sets
`executionSuccessful` to `false`. Read `limitations` and
`population.omitted_entries` in JSON to see what the scanner could not
inspect. A complete run with findings can execute successfully and still
exit with code 1.

## What it checks

The sensor validates, against the configuration you selected:

- configuration consistency: path safety, duplicate keys, body length
  bounds, custom-choice type contracts;
- fragment discovery: the ordinary population is the direct-child
  `.yaml` files under `<changesDir>/<unreleasedDir>`; `.yml` and nested
  entries produce findings, not silence;
- persisted-fragment semantics: kind, component, project, body, time,
  and custom values — requiredness from the config, upstream UTF-8 byte
  length semantics, canonical persisted identities.

Each diagnostic carries a stable `changie.*` rule ID and identifies the
source of the rule. Follow the source location, related settings and
suggested actions when present.

When you stage a deletion or rename, `changie lint --staged` reports the
old note path as `changie.fragment.entry_unsupported` with a partial result.
Check that the removal was intentional. If the destination is a fragment,
the sensor also checks its staged contents. Copying a note keeps the original
in the scan. Files such as `README.md` are outside the fragment population.

## Check fragments in an editor

With the source candidate, run both commands from the repository root.
The first saves a local schema. The second prints the file patterns
to associate with it.

```bash
cargo-allow changie schema --fragments --output target/changie/fragment.schema.json
cargo-allow changie schema --fragments --association
```

Both commands emit JSON. If a script passes `--format human` or
`--format sarif` to `changie schema`, remove the option or use
`--format json`. Earlier source builds accepted those values but still
wrote JSON. The schema command now rejects them before writing a file.
For a diagnostic report, use `cargo allow changie lint --format human`
or `cargo allow changie lint --format sarif`.

For example, in VS Code with the YAML extension, open the repository as
a single workspace folder and add this mapping to `yaml.schemas` in your
workspace settings. Keep any mappings you already use. This example uses
the patterns returned by this repository's configuration.

```json
{
  "yaml.schemas": {
    "./target/changie/fragment.schema.json": [
      ".changes/*.yaml",
      ".changes/.*.yaml",
      ".changes/.yaml"
    ]
  }
}
```

Copy the entire `fragment_uri_patterns` array from `--association`. The
first pattern covers ordinary names. The others include dotfiles such as
`.draft.yaml` and the file named `.yaml`.

Choose one set of patterns for the way your editor matches files. The two
YAML Language Server interfaces below were checked in 1.25.0 and 2.0.0.

| Consumer | Copy from `--association` | Example for `release notes` |
| --- | --- | --- |
| VS Code YAML live validation, matching the encoded document URI | `fragment_uri_patterns` | `release%20notes/*.yaml` |
| Integrations calling YAML Language Server's `getAssociatedSchemas` on a normalized resource | `fragment_resource_patterns` | `release notes/*.yaml` |
| Tools that need the repository path and supply their own glob rules | `fragment_path_patterns` | `release notes/*.yaml` |

Keep the escapes in the JSON. For instance, a literal `*` in a directory
name becomes `%2A` in a URI and `\\*` in a JSON resource pattern. Combining
both sets can select a sibling whose name contains a literal `%20`.
Normalized resources keep `#` and `?` encoded. If two directory names
normalize to the same resource, use an encoded URI matcher to distinguish
them.

YAML Language Server matches suffixes. If a nested project also uses
`.changes/`, exclude it from this mapping. For example, append
`"!vendor/**/.changes/{*.yaml,.*.yaml,.yaml}"` to the array to skip projects in
`vendor/`. A leading slash alone does not anchor the match. To limit the
mapping to one checkout, or if a parent directory starts with a dot, prefix
each pattern with the checkout’s full document URI, such as
`file:///home/sam/project/`. Use the same encoding as the patterns and
keep machine-specific paths in local settings.

Keep the official Changie schema for `.changie.yaml` itself. Open a
matching fragment and request completion after `kind: ` to see the
configured choices.

The editor warns about unknown top-level fields such as `tmie`. The
linter checks the fields it recognizes. If `time` is optional, an
otherwise valid note with `tmie` can pass lint. If `timeFormat` is set,
the linter reports a missing `time` field. Correct the spelling and
run `cargo allow changie lint` again.

If you have per-kind custom fields, select a kind before asking for
completion under `custom`. The editor can then offer the choices for
that kind. Changie writes integer choices as strings, such as `PR: "42"`.
The editor and sensor also accept `PR: 42` and `PR: "+42"`. The schema
checks the spelling of strings. Run the sensor to check numeric bounds.
You can omit optional choices or leave them empty or null.

Changie measures text in UTF-8 bytes. For a four-byte minimum, `éé` and
`🎉` both qualify. Editors count characters, so the schema checks the
exact limits for ASCII and conservative bounds for other text. Run
`cargo-allow changie lint` for the exact byte count. The generated
`x-changie-min-bytes` and `x-changie-max-bytes` annotations show the
bounds the sensor checks for bodies and text choices.

Regenerate the schema after changing the configuration or cleaning
`target/`. Recheck the patterns if you move the fragments. The
association's `schema_digest` covers the same bytes whether you use
`--output` or read stdout. If you cached an older schema, regenerate
it once to pick up the new portable `urn:cargo-allow:` identifier.

Changie 1.25 can write `time` even when the config omits `timeFormat`.
Keep the timestamp it generates, for example
`time: 2026-12-15T17:18:45.558435324-05:00`. With the default settings,
you can also omit the field or use `null`. The sensor recognizes plain
YAML dates and local date and time values separated by one or more
spaces in this mode, such as `time: 2026-12-15  10:02:12`.
An explicit `timeFormat` makes the field required and selects the static
RFC 3339 shape check, with offset hours up to 23 and minutes up to 59.
Without it, the linter follows the Changie 1.25.2 loader, which also
accepts an offset hour of 24 or minute of 60. Prefer `Z` or a standard
offset such as `-05:00` for portability.

The editor checks the spelling of a supplied timestamp. Run
`cargo-allow changie lint` to check calendar dates and offset ranges.
Use a scalar for `time`. The sensor rejects mappings, even if Changie
loads them without an error. The editor sees the same string for both
`time: 2026-12-15` and `time: "2026-12-15"`. The linter can see the
quotes and requires a full timestamp inside them for ordinary strings.
With the default settings, an explicit YAML tag overrides this distinction.
For example, `time: !!timestamp '2026-12-15'` is a date, while
`time: !!str 2026-12-15` is a string that needs a full timestamp.
For `!!binary`, the linter checks the Base64-decoded text as a timestamp
string. A date alone does not qualify. The editor schema checks the
scalar spelling and cannot decode tagged data. Use a plain timestamp
for editor validation.
Use Changie itself to verify Go time layouts and rendering.

## What it does not check

The sensor is static. It never executes Changie, renders templates,
batches, merges, or decides whether a change needs a release note.
`Partial`, `Unsupported`, and `NotProven` results render as themselves —
never as empty clean output. Exit code 0 requires a complete,
finding-free analysis.

## Why no Go, Aqua, or Changie is needed locally

The sensor is pure Rust over the exact bytes of the source subject you
select. There is no fallback to an ambient Changie installation; Go,
Aqua, and Changie can be entirely absent from your `PATH` with no change
in results. The pinned upstream conformance oracle
([#3154](https://github.com/EffortlessMetrics/cargo-allow/issues/3154))
and the release engine remain separate and unchanged.

## Source subjects

- **saved worktree** (default): the tracked working tree;
- **`--staged`**: the exact staged index — never dirty worktree bytes;
- **`--committed <rev>`**: an exact committed tree.

Config and fragment bytes always come from the same view; a staged
analysis cannot mix staged config with worktree fragments or the
inverse. The fragment root is derived from the selected config's own
`changesDir`/`unreleasedDir` inside that view.

## Config selection

Default discovery mirrors the pinned Changie 1.25 generation:
`.changie.yaml` before `.changie.yml`. When both exist the analysis
still runs but records the ambiguity. A malformed nearer config is
reported, never silently skipped in favor of the other name. Pass
`--config <path>` to select an explicit repository-relative config.

## Using the library directly

The sensor is also an embeddable library: `allow_files::changie`
(parse) and `allow_files::changie_lint` (compile/lint/sensor facade)
are public, feature-gated behind `allow-files/changie`. External
consumers compile against the exact packaged bytes with no
cargo-allow executable involved. The experimental compatibility
generation is `1.25`; diagnostic and effective-rule schema generations
are both `1`.

## Claim boundary

Static authoring contract only. Diagnostics say the contract is
satisfied or violated at a source location — they never claim Changie
rendered, batched, or merged anything, and never claim compilation,
type, or security proof.

## Supported versions and upgrades

The checked support record is
[`policy/changie-compatibility-matrix.toml`](../../policy/changie-compatibility-matrix.toml).
It states exactly which upstream Changie releases are supported, the
artifact identities behind each claim, the per-dimension results
(official schema / config load / `new` authoring / batch / Rust static
companion / source safety), and a reviewed disposition for every
retained difference.

Current claim, bounded by evidence:

- **1.25.2** — supported (experimental), backed by the hosted
  `changie-contract` lane (which also proves the history-corpus
  roundtrip under this exact module), the packaged external-consumer
  proof, and the repository self-dogfood.
- **1.25.0 / 1.25.1** — explicitly unsupported pending evidence. No
  hosted lane or artifact identities exist for them, so claiming
  "1.25.x" would be evidence-free inheritance.
- **Future releases** — fail visibly as unsupported; they never fall
  back to the nearest supported generation.

Adding a release is an explicit, reviewable step, never automatic:

1. Record the release's artifact identities (tag/commit, module, schema
   URL) in the matrix with `UnsupportedPendingEvidence`.
2. Add or refresh the retained fixtures and the hosted lane pin for the
   exact module version.
3. Run every dimension comparison the evidence supports; classify each
   observed difference with a reviewed disposition.
4. Flip the release to supported only when the difference list has zero
   unreviewed entries and the public wording names the exact release.

Normal lint and build steps never fetch upstream artifacts — all
identities are retained strings, and the hosted lane is CI-owned.

## Reporting a divergence

If the sensor and real Changie disagree:

- check the matrix first — the difference may already carry a
  disposition such as `StaticAuthoringStrongerThanBatch`;
- open a cargo-allow issue with the exact config, fragment, and both
  tools' outputs;
- upstream defects get a minimal reproduction reported to Changie
  following their issue-before-PR guidance, and the matrix records the
  link. No automation posts upstream, and an upstream discussion is
  never represented as endorsement.

The sensor remains **experimental** until, among other gates, an
upstream discussion is opened and recorded by a maintainer. Successful
package upload or self-dogfood green never promotes support by itself.
