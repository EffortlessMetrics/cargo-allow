# Direct-floor selection evidence

Selection explanations only; the companion JSON owns proof dispositions.
These paths start at each member's selected default/requested features;
they are local activation witnesses, not a complete cross-crate feature graph.

- Product: cargo-allow
- Package roots: cargo-allow
- Selected closure: allow-core, allow-diff, allow-files, allow-inventory, allow-match, allow-policy, allow-policy-legacy, allow-report, allow-rust, cargo-allow, effortless-repo-edit, effortless-repo-protocol, effortless-repo-snapshot
- Starting source commit: 6b143f46ee3533e7b9c0bfae158e1c85a6c26fb2
- Workspace projection: cargo-allow.direct-floor-product-workspace.v1
- Projected manifest digest: sha256:v1:e6fabff168f75940bde3bf194711a359cbb013a3d4438db6c0d8fe746f02afdd
- Certified member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit
- Execution member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit, crates/effortless-rust-source-index, crates/intent-model, crates/intent-protocol, crates/intent-engine
- Executed floor commit: e0c8028104efb5400c926eb54295ef6d63b218af
- Executed floor tree: d75da103ad203cf280fc30381cc979b388ed8ff5
- Receipt: direct-floor-proof-cargo-allow-v1.json
- Receipt SHA-256: sha256:v1:875e41689b6402f4dad02f281529ed8d616b7e625b0d06286774dc2209e24657
- Manifest-set digest: 07c29197cd2505242cbcb1f36525289392259b860d0bc8993c6d836d6ea1bd84
- Starting lock digest: 677c455a72a79837aeba6005453a67bf9dc451fa3f8eaa6e6e6792f1db913b9b
- Executed floor-lock digest: sha256:v1:d395b4928799f16061aa7ecaf9e1938cbc234163fcff04f915accded7b9354c9

| Owner | Table | Optional dependency | Disposition | Reason | Activation witnesses |
| --- | --- | --- | --- | --- | --- |
| allow-files | dependencies | yaml-rust2 | included | enabled by a selected feature path | allow-files/changie -> allow-files/dep:yaml-rust2 |
| allow-rust | dependencies | tree-sitter | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter |
| allow-rust | dependencies | tree-sitter-rust | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter-rust |

## Original-workspace topology preflight

Original locked-workspace topology contracts only; not direct-floor proof. These tests remain enforced before the product workspace is projected.

- Source commit: 6b143f46ee3533e7b9c0bfae158e1c85a6c26fb2
- Source tree: 9cda90b280e54396066917897557a337278266ae
- Original manifest digest: sha256:v1:ade9ede715032ac13c190fdf507cdcefbe45e5a2ff510005f5fe07d577b9e52a
- Original lock digest: sha256:v1:677c455a72a79837aeba6005453a67bf9dc451fa3f8eaa6e6e6792f1db913b9b
- Target: x86_64-unknown-linux-gnu
- Command: cargo test --locked --target x86_64-unknown-linux-gnu --target-dir target/floor-proof/source-workspace-target -p cargo-allow --bin cargo-allow -- --format pretty --color never ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly product_package_topology_tests::current_v2_authorities_drive_package_candidate publish_order_validation_tests::publish_order_covers_all_workspace_members release_prep_tests::published_release_versions_match_workspace
- Standard-output digest: sha256:v1:7364804cb8ceb0659a655756655ceaf8736375ee714516ad14cf5339a9f24291
- Standard-error digest: sha256:v1:76eebfc01099e37bfcfa0b06fb5fcc69b6ff5128fb2b20cbee347f6d81cafdea

- Passed before projection: ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly
- Passed before projection: package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly
- Passed before projection: product_package_topology_tests::current_v2_authorities_drive_package_candidate
- Passed before projection: publish_order_validation_tests::publish_order_covers_all_workspace_members
- Passed before projection: release_prep_tests::published_release_versions_match_workspace
