# Direct-floor selection evidence

Selection explanations only; the companion JSON owns proof dispositions.
These paths start at each member's selected default/requested features;
they are local activation witnesses, not a complete cross-crate feature graph.

- Product: cargo-allow
- Package roots: cargo-allow
- Selected closure: allow-core, allow-diff, allow-files, allow-inventory, allow-match, allow-policy, allow-policy-legacy, allow-report, allow-rust, cargo-allow, effortless-repo-edit, effortless-repo-protocol, effortless-repo-snapshot
- Starting source commit: f6a49a23f56dd773f90abad90ed1b512be5b03e6
- Workspace projection: cargo-allow.direct-floor-product-workspace.v1
- Projected manifest digest: sha256:v1:e6fabff168f75940bde3bf194711a359cbb013a3d4438db6c0d8fe746f02afdd
- Certified member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit
- Execution member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit, crates/effortless-rust-source-index, crates/intent-model, crates/intent-protocol, crates/intent-engine
- Executed floor commit: 5daf7fc8be9b10ad5215eae35f0025bfe67b0720
- Executed floor tree: f5ffed1c4fdc01911c0aad51689e60a8efc11fb7
- Receipt: direct-floor-proof-cargo-allow-v1.json
- Receipt SHA-256: sha256:v1:e01fdf3d7854d95e6c412514044bafa156aa7730e01212b3f5c585e665ce01a9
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

- Source commit: f6a49a23f56dd773f90abad90ed1b512be5b03e6
- Source tree: b466f41600a77f50a434f8b40d049d5afc058ac2
- Original manifest digest: sha256:v1:ade9ede715032ac13c190fdf507cdcefbe45e5a2ff510005f5fe07d577b9e52a
- Original lock digest: sha256:v1:b5d0627af7c416f0427ec18650ee1660b22db4095fe1dfe7d9735db1ac029dba
- Target: x86_64-unknown-linux-gnu
- Command: cargo test --locked --target x86_64-unknown-linux-gnu --target-dir target/floor-proof/source-workspace-target -p cargo-allow --bin cargo-allow -- --format pretty --color never ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly product_package_topology_tests::current_v2_authorities_drive_package_candidate publish_order_validation_tests::publish_order_covers_all_workspace_members release_prep_tests::published_release_versions_match_workspace
- Standard-output digest: sha256:v1:3956eca9af48dd768fc7394b1e298f0a6da12f5fef7bf153c1a3e5be759c94f8
- Standard-error digest: sha256:v1:715e5208d0f2f1ad1e3a5b0ea3eb65457d75a5f229c21b12312c89bd72d8e849

- Passed before projection: ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly
- Passed before projection: package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly
- Passed before projection: product_package_topology_tests::current_v2_authorities_drive_package_candidate
- Passed before projection: publish_order_validation_tests::publish_order_covers_all_workspace_members
- Passed before projection: release_prep_tests::published_release_versions_match_workspace
