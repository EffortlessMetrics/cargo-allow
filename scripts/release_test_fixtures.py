"""Synthetic post-publication topology for offline release tests only."""

import hashlib
from pathlib import Path
import tomllib


def write_published_fixture(destination: Path, *, synthetic_archives: bool = False) -> None:
    """Preserve the selection and bind offline archive stubs where used."""
    source = Path(__file__).resolve().parents[1] / "policy/product-package-topology-v2.toml"
    text = source.read_text(encoding="utf-8")
    if synthetic_archives:
        for row in tomllib.loads(text)["package"]:
            if row["product_family"] == "shared" and row["candidate_inclusion"] and row["publication_state"] == "Published":
                digest = hashlib.sha256(row["cargo_package_name"].encode()).hexdigest()
                text = text.replace(row["expected_registry_checksum"], "sha256:" + digest, 1)
    marker = 'cargo_package_name = "effortless-repo-edit"'
    before, writer = text.split(marker)
    writer, after = writer.split("[[package]]", 1)
    assert 'package_version = "0.1.1"' in writer
    assert 'publication_state = "UnpublishedInternal"' in writer
    assert "expected_registry_checksum" not in writer
    digest = hashlib.sha256(b"effortless-repo-edit").hexdigest()
    writer = writer.replace(
        'publication_state = "UnpublishedInternal"',
        f'publication_state = "Published"\nexpected_registry_checksum = "sha256:{digest}"',
    )
    destination.write_text(before + marker + writer + "[[package]]" + after, encoding="utf-8")
