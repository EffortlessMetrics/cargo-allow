# Direct-floor selection evidence

Selection explanations only; the companion JSON owns proof dispositions.
These paths start at each member's selected default/requested features;
they are local activation witnesses, not a complete cross-crate feature graph.

- Product: cargo-allow
- Package roots: cargo-allow
- Selected closure: allow-core, allow-diff, allow-files, allow-inventory, allow-match, allow-policy, allow-policy-legacy, allow-report, allow-rust, cargo-allow, effortless-repo-edit, effortless-repo-protocol, effortless-repo-snapshot
- Starting source commit: de012de18dac949f2abc74aeef9643b63e84902c
- Workspace projection: cargo-allow.direct-floor-product-workspace.v1
- Projected manifest digest: sha256:v1:e6fabff168f75940bde3bf194711a359cbb013a3d4438db6c0d8fe746f02afdd
- Certified member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit
- Execution member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit, crates/effortless-rust-source-index, crates/intent-model, crates/intent-protocol, crates/intent-engine
- Executed floor commit: 5c0574fc1df301ce26b46b774a9d4f40d91297a8
- Executed floor tree: e8784bc4119ce6b91e7be265e960f9793e65c03e
- Receipt: direct-floor-proof-cargo-allow-v1.json
- Receipt SHA-256: sha256:v1:91b4f45cdb84bf942700694113c5c891edc3b3e2bd4001eda083e67f6b64c303
- Manifest-set digest: 3e5ed7aee25f676112eb2ab78a9c214e06b67bb6ac5d2feb3d65565acf583d8c
- Starting lock digest: b5d0627af7c416f0427ec18650ee1660b22db4095fe1dfe7d9735db1ac029dba
- Executed floor-lock digest: sha256:v1:b2a6631f507fd3196662010a3405a13bfa230d45a86f713c5811c2cca6a4affd

| Owner | Table | Optional dependency | Disposition | Reason | Activation witnesses |
| --- | --- | --- | --- | --- | --- |
| allow-files | dependencies | yaml-rust2 | included | enabled by a selected feature path | allow-files/changie -> allow-files/dep:yaml-rust2 |
| allow-rust | dependencies | tree-sitter | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter |
| allow-rust | dependencies | tree-sitter-rust | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter-rust |

## Original-workspace topology preflight

Original locked-workspace topology contracts only; not direct-floor proof. These tests remain enforced before the product workspace is projected.

- Source commit: de012de18dac949f2abc74aeef9643b63e84902c
- Source tree: f855d3ea72a3fb8bcebc401484d82ad1336b4ffc
- Original manifest digest: sha256:v1:ade9ede715032ac13c190fdf507cdcefbe45e5a2ff510005f5fe07d577b9e52a
- Original lock digest: sha256:v1:b5d0627af7c416f0427ec18650ee1660b22db4095fe1dfe7d9735db1ac029dba
- Target: x86_64-unknown-linux-gnu
- Command: cargo test --locked --target x86_64-unknown-linux-gnu --target-dir target/floor-proof/source-workspace-target -p cargo-allow --bin cargo-allow -- --format pretty --color never ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly product_package_topology_tests::current_v2_authorities_drive_package_candidate publish_order_validation_tests::publish_order_covers_all_workspace_members release_prep_tests::published_release_versions_match_workspace
- Standard-output digest: sha256:v1:f20eb4a605b5172873748f9f8920a98145106cd5d1288dbd92492826b6e8bffe
- Standard-error digest: sha256:v1:f8cdb037a0dc832dfc87743c5418f81989743ad1fd7ae8767e30c4bc86c653c8

- Passed before projection: ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly
- Passed before projection: package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly
- Passed before projection: product_package_topology_tests::current_v2_authorities_drive_package_candidate
- Passed before projection: publish_order_validation_tests::publish_order_covers_all_workspace_members
- Passed before projection: release_prep_tests::published_release_versions_match_workspace
