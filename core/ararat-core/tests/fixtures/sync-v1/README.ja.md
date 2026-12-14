# 同期 v1 のワイヤfixture

- `records.json` はschema 1の全レコード種別について，UTF-8 JSON本文をバイト列として固定する．各操作のキーは本文と別に持つ．
- `endpoints.json` は各タプルと正準CBORの16進表記を収める．JSONオブジェクト `{"bytes":"…"}` はCBORのバイト列を表す．数値には符号なし64ビットの最大値が含まれるため，浮動小数点を経由せずに読み取る．
- `logs.json` は入れ子の分割をアーカイブするログと，ルートの利用時刻を1回だけ記録して復元するログの本文を固定する．
- `genesis-and-log.json` は架空の端末による署名済みの2リビジョンのメンバー表，空の初代スナップショット，認証済みの空のログを収める．テスト用の署名鍵とepoch鍵は `tests/sync_support/mod.rs` にある．
- `rfc9180-x25519-chacha.json` は `hpke` 0.13.0同梱の `test-vectors-5f503c5.json` から，base modeのX25519/HKDF-SHA256/ChaCha20-Poly1305の最初の暗号化例を抜粋した． [上流のベクトル](https://docs.rs/crate/hpke/0.13.0/source/test-vectors-5f503c5.json) · [ライセンス通知](../../../../../third_party/rust-sync/NOTICE)
