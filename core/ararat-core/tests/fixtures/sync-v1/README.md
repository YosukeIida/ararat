# Sync v1 wire fixtures

- `records.json` fixes the UTF-8 JSON bytes for each logical row (`json`) and its wire values (`fields`, keyed by kind, when split). The settings example uses `changed` to exercise every leaf because defaults require no puts.
- `endpoints.json` pairs each tuple with canonical CBOR hex. A JSON object of the form `{"bytes":"…"}` denotes a CBOR byte string. Numeric values include the maximum unsigned 64-bit sequence. Read them without converting through a floating-point value.
- `logs.json` fixes the log payload bytes for archiving a nested split and restoring it with one activity write on the root.
- `genesis-and-log.json` contains a signed two-revision synthetic roster, its signed empty genesis snapshot, and one authenticated empty log. Its fixture signing and epoch keys are in `tests/sync_support/mod.rs`.
- `rfc9180-x25519-chacha.json` extracts the first encryption from the base-mode X25519/HKDF-SHA256/ChaCha20-Poly1305 vector published with the `hpke` 0.13.0 crate. The upstream file is `test-vectors-5f503c5.json`. [Upstream vector](https://docs.rs/crate/hpke/0.13.0/source/test-vectors-5f503c5.json) · [Notices](../../../../../third_party/rust-sync/NOTICE)
