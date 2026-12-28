# 同期エラーの表示と次の操作（TASK-096）

同期画面の変更をレビューするときは，下表で操作ごとの案内と維持する文を確認する．同期の再試行条件，保存形式，中継の規約は変更しない．

従来は，Swift が知らない診断文をそのまま表示していた．一方，原文の一部はデバイスの削除や再試行の判定にも使っていた．Rust では復元と未確認のリビジョンを `StoreFailure` で区別する．Swift では `SyncIssue` が原文を分類し，直接表示する `storeMessage` と同期設定の `statusMessage` が同じ案内を使う．状態の照合に使う `storeReason` は原文を保持する．同期ログの `sync_stopped` には，定義済みの診断文と完全に一致した原文だけを残す．フォルダ名などに内部語が含まれても，利用者向けの文を置換したり，名前をログに出したりしない．

## 表示を変える場合

| 組 | 操作と条件 | 表示例 |
|---|---|---|
| G1 | デバイス一覧を受信中で，自動再試行が有効．無効なら G2 | Ararat couldn’t verify the list of devices. Ararat will retry automatically. |
| G2 | 同期中にグループやこの Mac の状態が変化 | Ararat couldn’t confirm the latest changes with the sync server. Reopen Sync settings and try again. |
| G3 | デバイスを追加 | Ararat couldn’t add this Mac to the group. Create a new invitation and try again. |
| G3 | フレーズで復旧 | Ararat couldn’t verify the recovery information. Check your recovery phrase and try again. |
| G3 | デバイスを削除，またはフレーズを変更 | Devices changed. Review the list again before continuing. |
| G3 | 同期サーバーを設定 | Ararat couldn’t use this sync server address. Check the HTTPS address with your operator and try again. |
| G4 | この Mac の記録とグループが一致しない | This Mac’s sync data doesn’t match the group. Check Devices on another Mac, remove this Mac there, then pair it again. |
| G5 | 同期データを検証できず，やり直せる操作を特定できない | Ararat couldn’t verify the sync data. Keep a backup of this Mac and contact support. |

## 維持する表示

| 操作または原文 | 既存の表示または扱い |
|---|---|
| フォルダの復元 | Restore the missing profile folder “Writer” in User Data, then click Retry. |
| 共有前の再確認 | Items changed. Review them again before sharing. |
| 参加結果が不明 | Ararat couldn’t confirm whether this Mac joined. Resume recovery to check. |
| 復旧データを開けない | This Mac could not open the group's recovery data. Update Ararat on all your Macs, then try again. |
| ペアリング中に確認に失敗 | This Mac couldn’t finish pairing. Click Cancel Pairing, then create a new invitation on your other Mac. ペアリング外では G5． |
| `Signed roster no longer admits this device`，`Writer replaced` | 削除と置き換えを区別し，別の Mac からペアリングする既存の案内を維持する． |
| `Writer sequence rejected` | Ararat couldn’t send this Mac’s edits. They’re still on this Mac. Click Retry to check again. |
| バックアップからの置き換え | `replacementFailure` がフレーズ変更中のコピー，グループの変更，検証失敗を区別する．Review Replacement… と Resume Replacement を使い分ける． |
| 旧版の文を表示する前提の試験 | `pairingMessagesOnlyAffectPairing` はペアリング外で原文が出るという期待を削除した．`rosterChangeOnlyAppearsOnceDuringRemoval` はどちらの原文でも同じ案内を一度だけ読み上げることを確認する． |

## 回帰試験に渡す原文

旧調査の203件と，現行の160件の和集合は210件．共通153件，現行のみ7件，旧調査のみ50件．現行は core の sync と storage，FFI の sync_actions と lib，Swift の WorkspaceSync で，内部語を含むエラー構築時の文字列リテラルを抽出した．件数は画面への到達数を表さない．旧調査にしかない文も試験に残す．

`syncDiagnosticsGiveAdviceWithoutInternalTerms` は次の表を読み，直接表示と同期設定の両方を検査する．新しい原文があれば，操作と利用者が取れる対応を確認して追記する．組は通常の表示を示す．上記の操作固有の案内がある場合はそちらを優先する．

| 原文 | 組 | 出典 |
|---|---|---|
| `Conflicting membership manifest` | G1 | 共通 |
| `Invalid roster transition` | G1 | 共通 |
| `Bootstrap does not end at the verified roster.` | G2 | 現行 |
| `Invalid replica epoch` | G2 | 共通 |
| `Invalid roster session` | G2 | 共通 |
| `Membership changes require an active verified writer.` | G2 | 現行 |
| `Missing epoch handoff` | G2 | 共通 |
| `Missing signed handoff` | G2 | 共通 |
| `Missing signed roster` | G2 | 共通 |
| `No pending handoff` | G2 | 共通 |
| `No restored writer to replace.` | G2 | 現行 |
| `No signed handoff for this recipient` | G2 | 共通 |
| `Reopen interrupted sync writer` | G2 | 共通 |
| `Restored writer changed` | G2 | 共通 |
| `Restored writer identities changed.` | G2 | 共通 |
| `Roster changed during bootstrap` | G2 | 共通 |
| `Roster changed during reset` | G2 | 共通 |
| `Save the new epoch keys before syncing` | G2 | 共通 |
| `Stale rotation writer` | G2 | 共通 |
| `Stale sync journal` | G2 | 共通 |
| `Stale sync writer` | G2 | 共通 |
| `Stale writer` | G2 | 共通 |
| `The relay returned an older epoch.` | G2 | 共通 |
| `Unexpected saved handoff` | G2 | 共通 |
| `Unknown roster revision` | G2 | 共通 |
| `Writer sequence rejected` | G2 | 共通 |
| `A different lineage is already pinned for this invitation` | G3 | 共通 |
| `Admission differs from the verified roster` | G3 | 共通 |
| `Admission handoff is outside the confirmed lineage` | G3 | 共通 |
| `Candidate cannot be admitted into this roster` | G3 | 共通 |
| `Candidate is missing from roster` | G3 | 共通 |
| `Collection floor below pairing anchor` | G3 | 旧調査 |
| `Duplicate pinned deletion` | G3 | 共通 |
| `Invalid pinned deletion evidence` | G3 | 共通 |
| `Invalid recovery handoff` | G3 | 共通 |
| `Missing admission handoff` | G3 | 共通 |
| `Missing pairing pin` | G3 | 共通 |
| `Missing recovery handoff` | G3 | 共通 |
| `Missing recovery journal` | G3 | 共通 |
| `Missing sponsor handoff` | G3 | 共通 |
| `Pairing anchor below collection floor` | G3 | 共通 |
| `Pairing anchor does not match the admitted device` | G3 | 共通 |
| `Pairing confirmation does not match the sponsor's lineage` | G3 | 共通 |
| `Pairing proof belongs to a different invitation or roster revision` | G3 | 共通 |
| `Pairing requires the current verified roster` | G3 | 共通 |
| `Recovery candidate keys disagree with the signed roster` | G3 | 共通 |
| `Recovery candidate or phrase is outside the verified roster` | G3 | 共通 |
| `Rotation differs from verified roster` | G3 | 共通 |
| `Rotation review does not match verified roster` | G3 | 共通 |
| `Sponsor pin mismatch` | G3 | 共通 |
| `Start before pairing pin` | G3 | 共通 |
| `Sync requires a pinned HTTPS or loopback origin` | G3 | 共通 |
| `The approved admission handoff is unavailable.` | G3 | 現行 |
| `The roster changed. Review the devices again.` | G3 | 共通 |
| `Unexpected recovery roster` | G3 | 共通 |
| `Unexpected rotation epoch` | G3 | 共通 |
| `Different independent writer` | G4 | 共通 |
| `Missing replica for independent pin` | G4 | 共通 |
| `Missing retired writer` | G4 | 共通 |
| `New admission conflicts with the previous pin` | G4 | 共通 |
| `Restored sync writer` | G4 | 共通 |
| `Roster does not extend pinned authority` | G4 | 共通 |
| `Signed roster no longer admits this device` | G4 | 共通 |
| `This sync incarnation is fenced` | G4 | 旧調査 |
| `Writer replaced` | G4 | 共通 |
| `A rotation needs the new epoch secret` | G5 | 旧調査 |
| `Acknowledgments are outside the verified roster` | G5 | 旧調査 |
| `Blob author not authorized by the roster` | G5 | 共通 |
| `Blob authorizing revision belongs to another epoch` | G5 | 共通 |
| `Blob names a future roster revision` | G5 | 共通 |
| `Blob outside authorized group or epoch` | G5 | 共通 |
| `Bootstrap did not reach the advertised roster` | G5 | 共通 |
| `Bootstrap does not extend the pinned roster` | G5 | 旧調査 |
| `Bootstrap does not match the signed roster.` | G5 | 共通 |
| `Bootstrap roster entry exceeds its limit` | G5 | 共通 |
| `Bootstrap roster page exceeds limits` | G5 | 共通 |
| `Checkpoint roster is outside the epoch` | G5 | 共通 |
| `Checkpoint upload changed` | G5 | 旧調査 |
| `Collection boundary conflicts with pin` | G5 | 共通 |
| `Conflicting writer position` | G5 | 共通 |
| `Contradictory operation at writer position` | G5 | 共通 |
| `Damaged sync journal` | G5 | 共通 |
| `Dependency outside log epoch` | G5 | 共通 |
| `Duplicate journal entry` | G5 | 共通 |
| `Epoch exhausted` | G5 | 共通 |
| `Epoch is missing from the verified roster` | G5 | 共通 |
| `Epoch overflow` | G5 | 共通 |
| `Epoch secret does not match the verified relay key` | G5 | 共通 |
| `Exclusive checkpoint cut changed` | G5 | 旧調査 |
| `Expired checkpoint stage` | G5 | 旧調査 |
| `Frozen target exceeds the checkpoint tail budget` | G5 | 旧調査 |
| `Frozen target no longer matches the durable writer` | G5 | 旧調査 |
| `HPKE handoff authentication failed` | G5 | 共通 |
| `HPKE handoff seal failed` | G5 | 共通 |
| `Handoff address mismatch` | G5 | 共通 |
| `Handoff does not match its signed digest` | G5 | 共通 |
| `Handoff does not name the pinned genesis key` | G5 | 共通 |
| `Handoff keys do not match the signed verifiers` | G5 | 共通 |
| `Handoff list does not match the roster` | G5 | 共通 |
| `Handoff recipient mismatch` | G5 | 共通 |
| `Handoff supplies a different genesis key` | G5 | 共通 |
| `Historical checkpoint roster is outside the epoch` | G5 | 旧調査 |
| `History exclusion differs from signed roster` | G5 | 旧調査 |
| `Independent pins changed during re-enrollment` | G5 | 旧調査 |
| `Independent pins unavailable` | G5 | 現行 |
| `Independent state pin fences this database` | G5 | 共通 |
| `Independent sync pins are required` | G5 | 共通 |
| `Independent sync pins are unavailable` | G5 | 共通 |
| `Independent sync pins fence this incarnation` | G5 | 共通 |
| `Independent writer advance failed` | G5 | 現行 |
| `Initial publication requires a verified cut in the admitted incarnation` | G5 | 旧調査 |
| `Initial publication writer no longer matches its pins` | G5 | 旧調査 |
| `Invalid HPKE handoff plaintext` | G5 | 共通 |
| `Invalid checkpoint stage renewal` | G5 | 旧調査 |
| `Invalid durable writer state` | G5 | 旧調査 |
| `Invalid handoff key` | G5 | 共通 |
| `Invalid handoff recipient` | G5 | 共通 |
| `Invalid historical checkpoint scope` | G5 | 旧調査 |
| `Invalid independent sync pins` | G5 | 共通 |
| `Invalid journal key` | G5 | 共通 |
| `Invalid journal row` | G5 | 共通 |
| `Invalid manifest signer or parent` | G5 | 共通 |
| `Invalid membership manifest` | G5 | 共通 |
| `Invalid or changing bootstrap handoff` | G5 | 共通 |
| `Invalid pinned roster` | G5 | 共通 |
| `Invalid roster member count` | G5 | 共通 |
| `Invalid roster member order or identity` | G5 | 共通 |
| `Invalid roster revision count` | G5 | 共通 |
| `Invalid roster signer` | G5 | 共通 |
| `Invalid verified writer position` | G5 | 共通 |
| `Invalid writer generation` | G5 | 共通 |
| `Invalid writer positions` | G5 | 共通 |
| `Log checkpoint scope mismatch` | G5 | 共通 |
| `Log clock precedes its epoch base` | G5 | 共通 |
| `Log dependencies precede the installed checkpoint` | G5 | 共通 |
| `Membership receipt names a different roster entry` | G5 | 共通 |
| `Missing handoff predecessor` | G5 | 共通 |
| `Missing independent pins` | G5 | 共通 |
| `Missing pinned deletion evidence` | G5 | 共通 |
| `Missing replacement handoff` | G5 | 共通 |
| `Missing restored writer` | G5 | 旧調査 |
| `Missing state pin` | G5 | 共通 |
| `Missing stored writer proof` | G5 | 旧調査 |
| `Missing verified manifest` | G5 | 共通 |
| `Missing writer sequence` | G5 | 共通 |
| `New checkpoint does not prove absence of the uncertain append` | G5 | 旧調査 |
| `Pinned root mismatch` | G5 | 共通 |
| `Prior epoch key is required for detached proof` | G5 | 旧調査 |
| `Re-enrollment requires a fenced incarnation` | G5 | 旧調査 |
| `Re-enrollment requires a fenced writer` | G5 | 旧調査 |
| `Read roster is behind its independent pin` | G5 | 旧調査 |
| `Recovery capsule and verified roster disagree` | G5 | 共通 |
| `Relay committed a different checkpoint` | G5 | 旧調査 |
| `Relay head is behind or contradicts the verified checkpoint` | G5 | 旧調査 |
| `Relay head is outside the requested epoch` | G5 | 旧調査 |
| `Relay returned a different checkpoint` | G5 | 旧調査 |
| `Relay roster is behind or inconsistent with independent pins` | G5 | 旧調査 |
| `Relay stored a different checkpoint chunk` | G5 | 旧調査 |
| `Relay target does not cover the independent pin` | G5 | 旧調査 |
| `Relay target is inconsistent with the verified roster` | G5 | 旧調査 |
| `Replacement conflicts with independent pin` | G5 | 共通 |
| `Replacement does not follow the approved roster.` | G5 | 共通 |
| `Replacement does not match the current roster` | G5 | 共通 |
| `Replacement does not match the current writer` | G5 | 共通 |
| `Replacement handoff is unavailable.` | G5 | 共通 |
| `Replacement history does not cover the independent pin` | G5 | 現行 |
| `Replacement identities or final head do not match the current roster` | G5 | 共通 |
| `Restored writer or independent anchor changed` | G5 | 旧調査 |
| `Retired checkpoint contradicts replayed streams` | G5 | 旧調査 |
| `Roster does not extend saved retirement` | G5 | 共通 |
| `Roster revision exhausted` | G5 | 共通 |
| `Roster scope or predecessor mismatch` | G5 | 共通 |
| `Roster signer is not active` | G5 | 共通 |
| `Rotation manifest does not use the signed clock floor` | G5 | 共通 |
| `Rotation receipt names a different roster entry` | G5 | 旧調査 |
| `Saved checkpoint cut changed` | G5 | 旧調査 |
| `Saved checkpoint disagrees with verified streams` | G5 | 旧調査 |
| `Sending is waiting for a checkpoint. The relay log limit is 1,024 entries or 8 MiB.` | G5 | 旧調査 |
| `Signed checkpoint disagrees with the locally verified cut` | G5 | 旧調査 |
| `Signed membership does not replace the confirmed writer` | G5 | 旧調査 |
| `Snapshot heads belong to another epoch` | G5 | 共通 |
| `Snapshot purpose, base or roster mismatch` | G5 | 共通 |
| `State pin changed during verification` | G5 | 共通 |
| `Sync writer generation exhausted` | G5 | 共通 |
| `Sync writer key mismatch` | G5 | 旧調査 |
| `The frozen rotation roster or heads changed.` | G5 | 旧調査 |
| `The new checkpoint is not available yet.` | G5 | 旧調査 |
| `The copy has a pending rotation handoff` | G5 | 共通 |
| `The restored copy belongs to a different independently pinned group` | G5 | 共通 |
| `The restored writer's signing key is unavailable.` | G5 | 共通 |
| `The signed transition does not replace the confirmed writer` | G5 | 旧調査 |
| `This workspace already has independent pins for a different writer` | G5 | 旧調査 |
| `Transition does not match manifest` | G5 | 共通 |
| `Unauthorized state writer` | G5 | 共通 |
| `Unexpected epoch-base or recovery change` | G5 | 共通 |
| `Unexpected replacement handoff` | G5 | 共通 |
| `Unknown pinned incarnation` | G5 | 共通 |
| `Unknown roster action` | G5 | 共通 |
| `Unknown state writer` | G5 | 共通 |
| `Unknown writer dependency` | G5 | 共通 |
| `Unordered writer positions` | G5 | 共通 |
| `Unverified writer dependency` | G5 | 共通 |
| `Verified state does not match independent pins` | G5 | 旧調査 |
| `Waiting for a checkpoint signed by an active device.` | G5 | 旧調査 |
| `Waiting for a checkpoint to verify the previous publication lease.` | G5 | 旧調査 |
| `Workspace has no matching independent writer anchor` | G5 | 共通 |
| `Writer generation exhausted` | G5 | 共通 |
| `Writer incarnation changed` | G5 | 共通 |
| `Writer roster is behind its independent pin` | G5 | 旧調査 |
| `Writer sequence exhausted` | G5 | 共通 |
