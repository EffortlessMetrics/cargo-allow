# Direct-floor selection evidence

Selection explanations only; the companion JSON owns proof dispositions.
These paths start at each member's selected default/requested features;
they are local activation witnesses, not a complete cross-crate feature graph.

- Product: cargo-allow
- Package roots: cargo-allow
- Selected closure: allow-core, allow-diff, allow-files, allow-inventory, allow-match, allow-policy, allow-policy-legacy, allow-report, allow-rust, cargo-allow, effortless-repo-edit, effortless-repo-protocol, effortless-repo-snapshot
- Starting source commit: 132c862588f0e5572e8e17fa2d77c9bc4e7da5e3
- Workspace projection: cargo-allow.direct-floor-product-workspace.v1
- Projected manifest digest: sha256:v1:0569deea30c4f2e31e89bee5024f12d5f753527cb39c2689435837c308e716ee
- Certified member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit
- Execution member paths: crates/cargo-allow, crates/allow-core, crates/allow-policy, crates/allow-inventory, crates/allow-files, crates/allow-rust, crates/allow-match, crates/allow-report, crates/allow-diff, crates/allow-policy-legacy, crates/effortless-repo-protocol, crates/effortless-repo-snapshot, crates/effortless-repo-edit, crates/effortless-rust-source-index, crates/intent-model, crates/intent-protocol, crates/intent-engine
- Executed floor commit: aad044aac3f0e123c49e792c89d29fac663dfc71
- Executed floor tree: c25bf1ed38271119648c763e3ceb5937e22dfc40
- Receipt: direct-floor-proof-cargo-allow-v1.json
- Receipt SHA-256: sha256:v1:bbc108d01f19f590b8092abca1e3fd103775f6a99fdb3338a961ad9a36f4192d
- Manifest-set digest: 2094d0cf8b3326b564c045700a115bca899eb08cf1228d7ac2902470bdb79ee7
- Starting lock digest: b53d28c7042fd99480e2c07d9b8d50d01f0bbc57561eeaefc0279d9a16109654
- Executed floor-lock digest: sha256:v1:f90da7a4a8a24fcad56f202e36e759d970a8c9066cc59b412d7253ac8f1141ad

| Owner | Table | Optional dependency | Disposition | Reason | Activation witnesses |
| --- | --- | --- | --- | --- | --- |
| allow-files | dependencies | yaml-rust2 | included | enabled by a selected feature path | allow-files/changie -> allow-files/dep:yaml-rust2 |
| allow-rust | dependencies | tree-sitter | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter |
| allow-rust | dependencies | tree-sitter-rust | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:tree-sitter-rust |
| allow-rust | target.cfg(unix).dependencies | rustix | included | enabled by a selected feature path | allow-rust/default -> allow-rust/syntax -> allow-rust/dep:rustix |

## Original-workspace topology preflight

Original locked-workspace topology contracts only; not direct-floor proof. These tests remain enforced before the product workspace is projected.

- Source commit: 132c862588f0e5572e8e17fa2d77c9bc4e7da5e3
- Source tree: 95908f7155a2a9cb3c9d364f8e13b65bca2b932e
- Original manifest digest: sha256:v1:cbf2c2e6cdbd80920d3c7116afe523778386f7f2c306f01dfc1e498ed8f53427
- Original lock digest: sha256:v1:b53d28c7042fd99480e2c07d9b8d50d01f0bbc57561eeaefc0279d9a16109654
- Target: x86_64-unknown-linux-gnu
- Command: cargo test --locked --target x86_64-unknown-linux-gnu --target-dir target/floor-proof/source-workspace-target -p cargo-allow --bin cargo-allow -- --format pretty --color never ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly product_package_topology_tests::current_v2_authorities_drive_package_candidate publish_order_validation_tests::publish_order_covers_all_workspace_members release_prep_tests::published_release_versions_match_workspace
- Standard-output digest: sha256:v1:2613a0b10f2c8cc578e34dffbbb2d50e882995b24eb82186562e903161b25148
- Standard-error digest: sha256:v1:d4348fc35d67e72224a1e9e970ad8c3a07980ff7e7c15ad2f4159643e70d251d

- Passed before projection: ci_lane_topology_tests::crate_sets_partition_the_workspace_exactly
- Passed before projection: package_topology_enforcement_tests::topology_classifies_every_workspace_package_exactly
- Passed before projection: product_package_topology_tests::current_v2_authorities_drive_package_candidate
- Passed before projection: publish_order_validation_tests::publish_order_covers_all_workspace_members
- Passed before projection: release_prep_tests::published_release_versions_match_workspace
