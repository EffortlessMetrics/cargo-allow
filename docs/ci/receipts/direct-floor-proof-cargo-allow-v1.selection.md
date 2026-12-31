# Direct-floor selection evidence

Selection explanations only; the companion JSON owns proof dispositions.
These paths start at each member's selected default/requested features;
they are local activation witnesses, not a complete cross-crate feature graph.

- Product: cargo-allow
- Package roots: cargo-allow
- Selected closure: allow-core, allow-diff, allow-files, allow-inventory, allow-match, allow-policy, allow-policy-legacy, allow-report, allow-rust, cargo-allow, effortless-repo-edit, effortless-repo-protocol, effortless-repo-snapshot
- Starting source commit: 46b6e415c4893903dc46287869ea6873e91ec6d3
- Workspace projection: cargo-allow.direct-floor-product-workspace.v1
- Projected manifest digest: sha256:v1:0569deea30c4f2e31e89bee5024f12d5f753527cb39c2689435837c308e716ee
- Certified member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit
- Execution member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit, crates/effortless-rust-source-index, crates/intent-model, crates/intent-protocol, crates/intent-engine
- Executed floor commit: 2954a62d4b03fa8364e2a8a4eb1b59d7fe894c43
- Executed floor tree: b185022ea4e86b466d27570529c0c8f63940ab02
- Receipt: direct-floor-proof-cargo-allow-v1.json
- Receipt SHA-256: sha256:v1:f234b75d2fd27e8d788392d5d1f614733fb6cb887c8a1e7c8213d27854dcad38
- Manifest-set digest: 1b946ec1aa31acf5b309176f9713e58273b1e7cb2f742e00bf78696e4922fe9d
- Starting lock digest: b60056398ae0106ab2dbf2794cda297349d2abf3740dfbbe27629ff4402652ef
- Executed floor-lock digest: sha256:v1:c3b6ca1fe691596c66a644b7fbb0fd072206f87d33c919a22fd032d9a4710be7

| Owner | Table | Optional dependency | Disposition | Reason | Activation witnesses |
| --- | --- | --- | --- | --- | --- |
| allow-files | dependencies | yaml-rust2 | included | enabled by a selected feature path | allow-files/changie -> allow-files/dep:yaml-rust2 |
| allow-rust | dependencies | tree-sitter | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter |
| allow-rust | dependencies | tree-sitter-rust | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter-rust |
| allow-rust | target.cfg(unix).dependencies | rustix | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:rustix |

## Original-workspace topology preflight

Original locked-workspace topology contracts only; not direct-floor proof. These tests remain enforced before the product workspace is projected.

- Source commit: 46b6e415c4893903dc46287869ea6873e91ec6d3
- Source tree: e5a0dafd5028e50d200daf76e5abefc1637fb23c
- Original manifest digest: sha256:v1:cbf2c2e6cdbd80920d3c7116afe523778386f7f2c306f01dfc1e498ed8f53427
- Original lock digest: sha256:v1:b60056398ae0106ab2dbf2794cda297349d2abf3740dfbbe27629ff4402652ef
- Target: x86_64-unknown-linux-gnu
- Command: cargo test --locked --target x86_64-unknown-linux-gnu --target-dir target/floor-proof/source-workspace-target -p cargo-allow --bin cargo-allow -- --format pretty --color never ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly product_package_topology_tests::current_v2_authorities_drive_package_candidate publish_order_validation_tests::publish_order_covers_all_workspace_members release_prep_tests::published_release_versions_match_workspace
- Standard-output digest: sha256:v1:745e1422cb2dc021bafaa14635bd4b2bed708b596e22045ec73e91e01138bf08
- Standard-error digest: sha256:v1:9c45f0b58d0d1481f91c51ad3ffddd0df6cc768fc44e174aa778c4e6e943b949

- Passed before projection: ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly
- Passed before projection: package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly
- Passed before projection: product_package_topology_tests::current_v2_authorities_drive_package_candidate
- Passed before projection: publish_order_validation_tests::publish_order_covers_all_workspace_members
- Passed before projection: release_prep_tests::published_release_versions_match_workspace
