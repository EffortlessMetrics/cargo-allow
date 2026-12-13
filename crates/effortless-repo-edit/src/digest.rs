//! Versioned content digests for apply receipts (#2602-C).

use sha2::{Digest, Sha256};

/// SHA-256 digest for exact byte bindings (`sha256:v1:...`).
pub fn sha256_v1_bytes(input: &[u8]) -> String {
    format_digest(&Sha256::digest(input))
}

pub(crate) fn sha256_v1_reader(source: impl std::io::Read) -> std::io::Result<String> {
    use std::io::BufRead;
    let mut source = std::io::BufReader::new(source);
    let mut digest = Sha256::new();
    loop {
        let bytes = source.fill_buf()?;
        if bytes.is_empty() {
            return Ok(format_digest(&digest.finalize()));
        }
        let count = bytes.len();
        digest.update(bytes);
        source.consume(count);
    }
}

fn format_digest(digest: &[u8]) -> String {
    let hex = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("sha256:v1:{hex}")
}
