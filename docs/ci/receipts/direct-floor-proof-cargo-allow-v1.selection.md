# Direct-floor selection evidence

Selection explanations only; the companion JSON owns proof dispositions.
These paths start at each member's selected default/requested features;
they are local activation witnesses, not a complete cross-crate feature graph.

- Product: cargo-allow
- Package roots: cargo-allow
- Selected closure: allow-core, allow-diff, allow-files, allow-inventory, allow-match, allow-policy, allow-policy-legacy, allow-report, allow-rust, cargo-allow, effortless-repo-edit, effortless-repo-protocol, effortless-repo-snapshot
- Starting source commit: 628bc8f08206bf27866f33b602c390eb6e5d9ae9
- Workspace projection: cargo-allow.direct-floor-product-workspace.v1
- Projected manifest digest: sha256:v1:e6fabff168f75940bde3bf194711a359cbb013a3d4438db6c0d8fe746f02afdd
- Certified member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit
- Execution member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit, crates/effortless-rust-source-index, crates/intent-model, crates/intent-protocol, crates/intent-engine
- Executed floor commit: 732d025def39c4878011c0e09c26a6ab28d64914
- Executed floor tree: 5e4426dd3ba42b21e3c6de6a06bbe2f72c494b71
- Receipt: direct-floor-proof-cargo-allow-v1.json
- Receipt SHA-256: sha256:v1:d3fa106a5cd0565a8757cb9fa1c6eda117a146934fd9c61c97608f3c164df74d
- Manifest-set digest: 3e5ed7aee25f676112eb2ab78a9c214e06b67bb6ac5d2feb3d65565acf583d8c
- Starting lock digest: b5d0627af7c416f0427ec18650ee1660b22db4095fe1dfe7d9735db1ac029dba
- Executed floor-lock digest: sha256:v1:709b8cc373e6c917eb6a1895b22bba92fae5128b490fa59a2b2cbc9ac73464d5

| Owner | Table | Optional dependency | Disposition | Reason | Activation witnesses |
| --- | --- | --- | --- | --- | --- |
| allow-files | dependencies | yaml-rust2 | included | enabled by a selected feature path | allow-files/changie -> allow-files/dep:yaml-rust2 |
| allow-rust | dependencies | tree-sitter | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter |
| allow-rust | dependencies | tree-sitter-rust | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter-rust |

## Original-workspace topology preflight

Original locked-workspace topology contracts only; not direct-floor proof. These tests remain enforced before the product workspace is projected.

- Source commit: 628bc8f08206bf27866f33b602c390eb6e5d9ae9
- Source tree: bf9b3a4e76865813febee82f74ce64d27fcaa771
- Original manifest digest: sha256:v1:ade9ede715032ac13c190fdf507cdcefbe45e5a2ff510005f5fe07d577b9e52a
- Original lock digest: sha256:v1:b5d0627af7c416f0427ec18650ee1660b22db4095fe1dfe7d9735db1ac029dba
- Target: x86_64-unknown-linux-gnu
- Command: cargo test --locked --target x86_64-unknown-linux-gnu --target-dir target/floor-proof/source-workspace-target -p cargo-allow --bin cargo-allow -- --format pretty --color never ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly product_package_topology_tests::current_v2_authorities_drive_package_candidate publish_order_validation_tests::publish_order_covers_all_workspace_members release_prep_tests::published_release_versions_match_workspace
- Standard-output digest: sha256:v1:4a0d32693c122367725a6b3937e9300eb98e08032944b14a7d0b339f8fc03f00
- Standard-error digest: sha256:v1:3c5fdcacb5bd4c2a3e8f771888d311d1bdd04503c2e249ef72d50bcdc80b9554

- Passed before projection: ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly
- Passed before projection: package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly
- Passed before projection: product_package_topology_tests::current_v2_authorities_drive_package_candidate
- Passed before projection: publish_order_validation_tests::publish_order_covers_all_workspace_members
- Passed before projection: release_prep_tests::published_release_versions_match_workspace
