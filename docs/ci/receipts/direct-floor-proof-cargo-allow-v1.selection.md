# Direct-floor selection evidence

Selection explanations only; the companion JSON owns proof dispositions.
These paths start at each member's selected default/requested features;
they are local activation witnesses, not a complete cross-crate feature graph.

- Product: cargo-allow
- Package roots: cargo-allow
- Selected closure: allow-core, allow-diff, allow-files, allow-inventory, allow-match, allow-policy, allow-policy-legacy, allow-report, allow-rust, cargo-allow, effortless-repo-edit, effortless-repo-protocol, effortless-repo-snapshot
- Starting source commit: 9c1999a39af529ce88a5d34627ca209e0ad271af
- Workspace projection: cargo-allow.direct-floor-product-workspace.v1
- Projected manifest digest: sha256:v1:e6fabff168f75940bde3bf194711a359cbb013a3d4438db6c0d8fe746f02afdd
- Certified member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit
- Execution member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit, crates/effortless-rust-source-index, crates/intent-model, crates/intent-protocol, crates/intent-engine
- Executed floor commit: e5682313575da91998397615cf8cc6ffb7433aa0
- Executed floor tree: d776826b2a4e77c50becdaaec6ce5674476bcc55
- Receipt: direct-floor-proof-cargo-allow-v1.json
- Receipt SHA-256: sha256:v1:1c43aaf6acd5c47ef976c2c48cad504c878a81d957a71df4288d00585151d132
- Manifest-set digest: 3e5ed7aee25f676112eb2ab78a9c214e06b67bb6ac5d2feb3d65565acf583d8c
- Starting lock digest: b5d0627af7c416f0427ec18650ee1660b22db4095fe1dfe7d9735db1ac029dba
- Executed floor-lock digest: sha256:v1:4d17505db4d935191bb024cdf88449ada209e27464fe7f9838e5a4145a9ba0a0

| Owner | Table | Optional dependency | Disposition | Reason | Activation witnesses |
| --- | --- | --- | --- | --- | --- |
| allow-files | dependencies | yaml-rust2 | included | enabled by a selected feature path | allow-files/changie -> allow-files/dep:yaml-rust2 |
| allow-rust | dependencies | tree-sitter | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter |
| allow-rust | dependencies | tree-sitter-rust | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter-rust |

## Original-workspace topology preflight

Original locked-workspace topology contracts only; not direct-floor proof. These tests remain enforced before the product workspace is projected.

- Source commit: 9c1999a39af529ce88a5d34627ca209e0ad271af
- Source tree: d3ba414b26d10cb43a37ab36e6908f9b0bd820ce
- Original manifest digest: sha256:v1:ade9ede715032ac13c190fdf507cdcefbe45e5a2ff510005f5fe07d577b9e52a
- Original lock digest: sha256:v1:b5d0627af7c416f0427ec18650ee1660b22db4095fe1dfe7d9735db1ac029dba
- Target: x86_64-unknown-linux-gnu
- Command: cargo test --locked --target x86_64-unknown-linux-gnu --target-dir target/floor-proof/source-workspace-target -p cargo-allow --bin cargo-allow -- --format pretty --color never ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly product_package_topology_tests::current_v2_authorities_drive_package_candidate publish_order_validation_tests::publish_order_covers_all_workspace_members release_prep_tests::published_release_versions_match_workspace
- Standard-output digest: sha256:v1:fe3d361dc38dc1575a2d16bfcbad444313a52aa2efd594793e63153e0069462d
- Standard-error digest: sha256:v1:37123b8095fedaa9d2d222224dbc034d719772c1bde93e25e39af01f0290ae11

- Passed before projection: ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly
- Passed before projection: package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly
- Passed before projection: product_package_topology_tests::current_v2_authorities_drive_package_candidate
- Passed before projection: publish_order_validation_tests::publish_order_covers_all_workspace_members
- Passed before projection: release_prep_tests::published_release_versions_match_workspace
