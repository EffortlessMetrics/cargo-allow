# Direct-floor selection evidence

Selection explanations only; the companion JSON owns proof dispositions.
These paths start at each member's selected default/requested features;
they are local activation witnesses, not a complete cross-crate feature graph.

- Product: cargo-allow
- Package roots: cargo-allow
- Selected closure: allow-core, allow-diff, allow-files, allow-inventory, allow-match, allow-policy, allow-policy-legacy, allow-report, allow-rust, cargo-allow, effortless-repo-edit, effortless-repo-protocol, effortless-repo-snapshot
- Starting source commit: 879121235aa7e5e942fb776a599c45fde1d1c64c
- Workspace projection: cargo-allow.direct-floor-product-workspace.v1
- Projected manifest digest: sha256:v1:0569deea30c4f2e31e89bee5024f12d5f753527cb39c2689435837c308e716ee
- Certified member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit
- Execution member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit, crates/effortless-rust-source-index, crates/intent-model, crates/intent-protocol, crates/intent-engine
- Executed floor commit: a7e3b7c0727e96abe679eb2dee4b9a87d5830ee8
- Executed floor tree: 01e7f78bae798a62b32ea9e984919deedc07d9f6
- Receipt: direct-floor-proof-cargo-allow-v1.json
- Receipt SHA-256: sha256:v1:8d748e1c126679ad27a3d89c62a6e4022e82be020024d7d5730e4a5234f92eef
- Manifest-set digest: 31f9cc3aae6f444c5d1288a3c64a75b5a3563073c3d2916619cc744b121010f2
- Starting lock digest: b53d28c7042fd99480e2c07d9b8d50d01f0bbc57561eeaefc0279d9a16109654
- Executed floor-lock digest: sha256:v1:700e777492cc713eb1fdb2deff39f802320c504ba2f17398801148389595ec52

| Owner | Table | Optional dependency | Disposition | Reason | Activation witnesses |
| --- | --- | --- | --- | --- | --- |
| allow-files | dependencies | yaml-rust2 | included | enabled by a selected feature path | allow-files/changie -> allow-files/dep:yaml-rust2 |
| allow-rust | dependencies | tree-sitter | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter |
| allow-rust | dependencies | tree-sitter-rust | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter-rust |
| allow-rust | target.cfg(unix).dependencies | rustix | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:rustix |

## Original-workspace topology preflight

Original locked-workspace topology contracts only; not direct-floor proof. These tests remain enforced before the product workspace is projected.

- Source commit: 879121235aa7e5e942fb776a599c45fde1d1c64c
- Source tree: 952ab30ee9de7e0b9685df8d6b57abc0e43c503e
- Original manifest digest: sha256:v1:cbf2c2e6cdbd80920d3c7116afe523778386f7f2c306f01dfc1e498ed8f53427
- Original lock digest: sha256:v1:b53d28c7042fd99480e2c07d9b8d50d01f0bbc57561eeaefc0279d9a16109654
- Target: x86_64-unknown-linux-gnu
- Command: cargo test --locked --target x86_64-unknown-linux-gnu --target-dir target/floor-proof/source-workspace-target -p cargo-allow --bin cargo-allow -- --format pretty --color never ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly product_package_topology_tests::current_v2_authorities_drive_package_candidate publish_order_validation_tests::publish_order_covers_all_workspace_members release_prep_tests::published_release_versions_match_workspace
- Standard-output digest: sha256:v1:e5588c90872f90a6b6251e2eb1ca0bc0d21ba278c8fb7f51bac7c7cfcb1337f5
- Standard-error digest: sha256:v1:8f73da76cd1f41437771683c6d89887d28c408083b509c6dc6c8038c1ad5d7c3

- Passed before projection: ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly
- Passed before projection: package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly
- Passed before projection: product_package_topology_tests::current_v2_authorities_drive_package_candidate
- Passed before projection: publish_order_validation_tests::publish_order_covers_all_workspace_members
- Passed before projection: release_prep_tests::published_release_versions_match_workspace
