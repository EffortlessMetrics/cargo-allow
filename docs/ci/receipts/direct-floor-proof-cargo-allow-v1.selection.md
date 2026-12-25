# Direct-floor selection evidence

Selection explanations only; the companion JSON owns proof dispositions.
These paths start at each member's selected default/requested features;
they are local activation witnesses, not a complete cross-crate feature graph.

- Product: cargo-allow
- Package roots: cargo-allow
- Selected closure: allow-core, allow-diff, allow-files, allow-inventory, allow-match, allow-policy, allow-policy-legacy, allow-report, allow-rust, cargo-allow, effortless-repo-edit, effortless-repo-protocol, effortless-repo-snapshot
- Starting source commit: 87561d9c3d786995f809564cd4558d3ca70a8d0e
- Workspace projection: cargo-allow.direct-floor-product-workspace.v1
- Projected manifest digest: sha256:v1:0569deea30c4f2e31e89bee5024f12d5f753527cb39c2689435837c308e716ee
- Certified member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit
- Execution member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit, crates/effortless-rust-source-index, crates/intent-model, crates/intent-protocol, crates/intent-engine
- Executed floor commit: 0fe1ff4218fa37350d533c5679ff44ed77f86cd2
- Executed floor tree: 912bc294216c4d9df1ff385aae7e0a6e2572aa4d
- Receipt: direct-floor-proof-cargo-allow-v1.json
- Receipt SHA-256: sha256:v1:634c735bf925e51af838eb8b545bd0fb28829ad3b067b65f5ab14e4c71780a5f
- Manifest-set digest: aa4418775f1b4a4049bccc9f15109325e025e620eb38495ddc2b3cb332745a34
- Starting lock digest: 22e019581361c49b5175a29373c764ce6fd3c88fb7431b838141ea4c7e84e504
- Executed floor-lock digest: sha256:v1:287ce84fae8d10668d62f49e331668cde7a2f2db421584d3b33e91d7aabde475

| Owner | Table | Optional dependency | Disposition | Reason | Activation witnesses |
| --- | --- | --- | --- | --- | --- |
| allow-files | dependencies | yaml-rust2 | included | enabled by a selected feature path | allow-files/changie -> allow-files/dep:yaml-rust2 |
| allow-rust | dependencies | tree-sitter | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter |
| allow-rust | dependencies | tree-sitter-rust | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter-rust |
| allow-rust | target.cfg(unix).dependencies | rustix | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:rustix |

## Original-workspace topology preflight

Original locked-workspace topology contracts only; not direct-floor proof. These tests remain enforced before the product workspace is projected.

- Source commit: 87561d9c3d786995f809564cd4558d3ca70a8d0e
- Source tree: 5489e4aedfc3fa601c4ca94c851958b41b692447
- Original manifest digest: sha256:v1:cbf2c2e6cdbd80920d3c7116afe523778386f7f2c306f01dfc1e498ed8f53427
- Original lock digest: sha256:v1:22e019581361c49b5175a29373c764ce6fd3c88fb7431b838141ea4c7e84e504
- Target: x86_64-unknown-linux-gnu
- Command: cargo test --locked --target x86_64-unknown-linux-gnu --target-dir target/floor-proof/source-workspace-target -p cargo-allow --bin cargo-allow -- --format pretty --color never ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly product_package_topology_tests::current_v2_authorities_drive_package_candidate publish_order_validation_tests::publish_order_covers_all_workspace_members release_prep_tests::published_release_versions_match_workspace
- Standard-output digest: sha256:v1:b159ad8e1504976bfb4075f5fd9f62a92a7a4966d443dcad8e0ead522c574a89
- Standard-error digest: sha256:v1:69b70151953c4c5fd8ae745eff6fc9c2a0d51db647f2b98c84d6e23011c16b0b

- Passed before projection: ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly
- Passed before projection: package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly
- Passed before projection: product_package_topology_tests::current_v2_authorities_drive_package_candidate
- Passed before projection: publish_order_validation_tests::publish_order_covers_all_workspace_members
- Passed before projection: release_prep_tests::published_release_versions_match_workspace
