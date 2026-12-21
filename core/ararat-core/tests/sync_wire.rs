mod sync_support;

use ararat_core::sync::{
    crypto::{self, Epoch, HandoffScope},
    records, snapshot,
    wire::*,
};
use hpke::{
    Deserializable, Kem, OpModeR, Serializable, aead::ChaCha20Poly1305, kdf::HkdfSha256,
    kem::X25519HkdfSha256,
};
use serde_json::{Value as Json, json};
use sync_support::*;

fn vector(value: &Json) -> Value {
    match value {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => uint(n.as_u64().unwrap()),
        Json::String(s) => text(s),
        Json::Array(children) => array(children.iter().map(vector)),
        Json::Object(fields) => bytes(unhex_vec(fields["bytes"].as_str().unwrap())),
    }
}

fn unhex_vec(s: &str) -> Vec<u8> {
    s.as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn golden_schema_one_bodies_match_strict_typed_projection() {
    let data: Json = serde_json::from_str(include_str!("fixtures/sync-v1/records.json")).unwrap();
    for case in data.as_array().unwrap() {
        let key = Key::v1(case["kind"].as_str().unwrap(), case["id"].as_str().unwrap());
        let expected = case["json"].as_str().unwrap();
        if let Some(fields) = case["fields"].as_object() {
            let row = Operation {
                key: key.clone(),
                verb: if key.kind == "settings" {
                    Verb::Put
                } else {
                    Verb::Create
                },
                body: Some(
                    case["changed"]
                        .as_str()
                        .unwrap_or(expected)
                        .as_bytes()
                        .to_vec(),
                ),
            };
            let expanded = records::expand(&row, None).unwrap();
            assert_eq!(expanded.len(), fields.len());
            for op in expanded {
                assert_eq!(op.key.id, key.id);
                assert_eq!(
                    op.body.as_deref().unwrap(),
                    fields[&op.key.kind].as_str().unwrap().as_bytes()
                );
            }
        }
        let body = records::parse(&key, expected.as_bytes())
            .unwrap_or_else(|error| panic!("{key:?}: {error:?}"))
            .unwrap();
        assert_eq!(serde_json::to_string(&body).unwrap(), expected, "{key:?}");
        if let Ok(mut value @ Json::Object(_)) = serde_json::from_str::<Json>(expected) {
            value
                .as_object_mut()
                .unwrap()
                .insert("unsupported".into(), json!(false));
            assert!(
                records::parse(&key, &serde_json::to_vec(&value).unwrap()).is_err(),
                "{key:?}"
            );
        }
    }
    let settings = ararat_core::model::Settings::default();
    let expected = data
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["kind"] == "settings")
        .unwrap()["json"]
        .as_str()
        .unwrap();
    assert_eq!(serde_json::to_string(&settings).unwrap(), expected);
    assert!(
        records::parse(
            &Key::v1("settings", "workspace"),
            br#"{"theme":"System","theme":"Dark"}"#
        )
        .is_err()
    );
}

#[test]
fn endpoint_tuples_match_independently_encoded_golden_bytes() {
    let vectors: Json =
        serde_json::from_str(include_str!("fixtures/sync-v1/endpoints.json")).unwrap();
    for (name, case) in vectors.as_object().unwrap() {
        let value = vector(&case["value"]);
        let golden = unhex_vec(case["hex"].as_str().unwrap());
        assert_eq!(encode(&value), golden, "{name}");
        assert_eq!(decode(&golden, 4096).unwrap(), value, "{name}");
    }
    assert_eq!(
        encode(
            &Head {
                dot: Dot {
                    epoch: 1,
                    device: [0x22; 32],
                    seq: u64::MAX
                },
                digest: [0x25; 32]
            }
            .value()
        ),
        unhex_vec(vectors["log-put.response"]["hex"].as_str().unwrap())
    );
}

#[test]
fn rejects_noncanonical_and_oversized_encodings_before_allocating() {
    for raw in [
        &[0x18, 0][..],
        &[0x9f, 0xff],
        &[0x81],
        &[0xf6, 0xf6],
        &[0x63, 0xff, 0xff, 0xff],
        &[0xa0],
        &[0x5a, 0xff, 0xff, 0xff, 0xff],
    ] {
        assert!(decode(raw, 4096).is_err(), "{raw:?}");
    }
    let mut deep = vec![0x81; 128];
    deep.push(0xf6);
    assert!(decode(&deep, 4096).is_err());
    assert!(decode(&[0x80], 0).is_err());
    assert!(
        Log::parse(&array([
            bytes([0; 32]),
            array([]),
            Clock::default().value(),
            array(vec![
                Operation {
                    key: Key::v1("settings", "workspace"),
                    verb: Verb::Delete,
                    body: None
                }
                .value();
                2
            ])
        ]))
        .is_err()
    );
}

#[test]
fn later_fields_count_towards_the_padded_log_limit() {
    let (epoch, _, _, _) = fixture();
    let header = seal(&Default::default(), &epoch, &A, Vec::new(), 10).header;
    let payload = |size| {
        let mut field = note("tab");
        field.body.as_mut().unwrap().resize(size, b' ');
        encode(&Log {
            base: epoch.base(),
            dependencies: vec![],
            clock: Clock { device: device(&A), ..Default::default() },
            operations: vec![field],
        }.value())
    };
    let overhead = payload(LOG_LIMIT).len() - LOG_LIMIT;
    let fits = LOG_LIMIT - 4 - overhead;
    assert!(epoch.seal(header.clone(), &payload(fits), &A).is_ok());
    assert!(epoch.seal(header, &payload(fits + 1), &A).is_err());
}

#[test]
fn signed_genesis_and_ciphertext_are_bound_to_scope() {
    let (epoch, _, mut genesis, mut lineage) = fixture();
    genesis.chunks[0][300] ^= 1;
    assert!(snapshot::verify(&epoch, &genesis, 0).is_err());
    lineage[1][100] ^= 1;
    assert!(
        Epoch::verify_roster(
            &lineage,
            GROUP,
            GENERATION,
            crypto::public_key(&A),
            &CONTENT
        )
        .is_err()
    );
    let (_, _, _, lineage) = fixture();
    assert!(
        Epoch::verify_roster(&lineage, GROUP, [0; 16], crypto::public_key(&A), &CONTENT).is_err()
    );
    let sealed = seal(&Default::default(), &epoch, &A, Vec::new(), 10);
    assert!(epoch.open(&sealed.raw, &[0; 32]).is_err());
    let mut tampered = sealed.raw.clone();
    tampered[400] ^= 1;
    assert!(epoch.open(&tampered, &sealed.header.name).is_err());
}

#[test]
fn rfc9180_base_vector_and_non_genesis_handoff() {
    let vector: Json =
        serde_json::from_str(include_str!("fixtures/sync-v1/rfc9180-x25519-chacha.json")).unwrap();
    let field = |name: &str| unhex_vec(vector[name].as_str().unwrap());
    let sk = <X25519HkdfSha256 as Kem>::PrivateKey::from_bytes(&field("skRm")).unwrap();
    let enc = <X25519HkdfSha256 as Kem>::EncappedKey::from_bytes(&field("enc")).unwrap();
    let plaintext = hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, X25519HkdfSha256>(
        &OpModeR::Base,
        &sk,
        &enc,
        &field("info"),
        &field("ct"),
        &field("aad"),
    )
    .unwrap();
    assert_eq!(plaintext, field("pt"));

    let scope = HandoffScope {
        group: GROUP,
        epoch: 7,
        revision: 9,
        device: device(&B),
        prior_roster: [12; 32],
        recipient: X25519HkdfSha256::sk_to_pk(&sk).to_bytes().into(),
    };
    let secret: [u8; 32] = sk.to_bytes().into();
    let handoff = [[2; 32], [3; 32], crypto::public_key(&A)];
    let raw = crypto::seal_handoff(scope, &handoff).unwrap();
    assert_eq!(
        *crypto::open_handoff(scope, &secret, &raw, &crypto::digest(&raw)).unwrap(),
        handoff
    );
    for changed in [
        HandoffScope {
            epoch: scope.epoch + 1,
            ..scope
        },
        HandoffScope {
            revision: scope.revision + 1,
            ..scope
        },
        HandoffScope {
            group: [9; 16],
            ..scope
        },
        HandoffScope {
            device: [3; 32],
            ..scope
        },
        HandoffScope {
            prior_roster: [1; 32],
            ..scope
        },
        HandoffScope {
            recipient: [0; 32],
            ..scope
        },
    ] {
        assert!(crypto::open_handoff(changed, &secret, &raw, &crypto::digest(&raw)).is_err());
    }
    assert!(
        crypto::seal_handoff(
            HandoffScope {
                recipient: [0; 32],
                ..scope
            },
            &handoff
        )
        .is_err()
    );
}

#[test]
fn frozen_signed_log_verifies_through_the_rust_reader() {
    let (epoch, _, _, _) = fixture();
    let log: Json =
        serde_json::from_str(include_str!("fixtures/sync-v1/genesis-and-log.json")).unwrap();
    let name = unhex(log["log_name"].as_str().unwrap()).unwrap();
    let opened = epoch
        .open(&unhex_vec(log["log"].as_str().unwrap()), &name)
        .unwrap();
    let mut state = ararat_core::sync::merge::LogState::default();
    let batch = state
        .admit(&epoch, opened, 1_790_000_000_000)
        .unwrap()
        .unwrap();
    assert_eq!(
        batch.head.digest,
        unhex(log["log_chain"].as_str().unwrap()).unwrap()
    );
    assert_eq!(batch.head.dot.seq, 1);
}

#[test]
fn published_ed25519_and_xchacha_vectors_match_the_resolved_primitives() {
    use chacha20poly1305::{
        KeyInit, XChaCha20Poly1305, XNonce,
        aead::{Aead, Payload},
    };
    use ed25519_dalek::{Signature, Signer, SigningKey};
    let seed = unhex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60").unwrap();
    let public = unhex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a").unwrap();
    let signature = unhex(concat!(
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155",
        "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
    ))
    .unwrap();
    let key = SigningKey::from_bytes(&seed);
    assert_eq!(key.verifying_key().to_bytes(), public);
    assert_eq!(key.sign(b"").to_bytes(), signature);
    key.verifying_key()
        .verify_strict(b"", &Signature::from_bytes(&signature))
        .unwrap();

    let key =
        unhex::<32>("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f").unwrap();
    let iv = unhex::<24>("404142434445464748494a4b4c4d4e4f5051525354555657").unwrap();
    let aad = unhex_vec("50515253c0c1c2c3c4c5c6c7");
    let msg = unhex_vec(concat!(
        "4c616469657320616e642047656e746c656d656e206f662074686520636c6173",
        "73206f66202739393a204966204920636f756c64206f6666657220796f75206f",
        "6e6c79206f6e652074697020666f7220746865206675747572652c2073756e73",
        "637265656e20776f756c642062652069742e"
    ));
    let expected = unhex_vec(concat!(
        "bd6d179d3e83d43b9576579493c0e939572a1700252bfaccbed2902c21396cbb",
        "731c7f1b0b4aa6440bf3a82f4eda7e39ae64c6708c54c216cb96b72e1213b452",
        "2f8c9ba40db5d945b11b69b982c1bb9e3f3fac2bc369488f76b2383565d3fff9",
        "21f9664c97637da9768812f615c68b13b52ec0875924c1c7987947deafd8780acf49"
    ));
    let sealed = XChaCha20Poly1305::new((&key).into())
        .encrypt(
            XNonce::from_slice(&iv),
            Payload {
                msg: &msg,
                aad: &aad,
            },
        )
        .unwrap();
    assert_eq!(sealed, expected);
}

#[test]
fn a_non_genesis_sponsors_handoff_requires_its_signed_roster_digest() {
    let (_, _, _, mut roster) = fixture();
    let seed = [61; 32];
    let candidate = device(&seed);
    let recipient = X25519HkdfSha256::derive_keypair(&seed);
    let recipient_pub: [u8; 32] = recipient.1.to_bytes().into();
    let recipient_sec: [u8; 32] = recipient.0.to_bytes().into();
    let predecessor = roster.last().unwrap();
    let prior = crypto::digest(predecessor);
    let handoff = crypto::seal_handoff(
        HandoffScope {
            group: GROUP,
            epoch: 1,
            revision: 3,
            device: candidate,
            prior_roster: prior,
            recipient: recipient_pub,
        },
        &[[53; 32], CONTENT, crypto::public_key(&A)],
    )
    .unwrap();
    let entry = decode(predecessor, CHUNK_LIMIT).unwrap();
    let mut statement = entry.as_array().unwrap()[0].as_array().unwrap().clone();
    statement[4] = uint(3);
    statement[5] = bytes(prior);
    let mut members = statement[7].as_array().unwrap().to_vec();
    members.push(array([
        bytes(candidate),
        bytes(crypto::public_key(&seed)),
        bytes(recipient_pub),
    ]));
    members.sort_by_key(|row| row.as_array().unwrap()[0].as_bytes().unwrap().clone());
    statement[7] = array(members);
    statement[13] = array([array([bytes(candidate), bytes(crypto::digest(&handoff))])]);
    let rendezvous = bytes([39; 16]);
    let proof = crypto::sign(
        &seed,
        &array([
            text("ararat-sync/v1/admit"),
            bytes(GROUP),
            bytes(prior),
            uint(3),
            rendezvous.clone(),
            bytes(candidate),
            bytes(crypto::public_key(&seed)),
            bytes(recipient_pub),
        ]),
    );
    statement[15] = array([bytes(candidate), rendezvous, bytes(proof)]);
    let statement = array(statement);
    let signer = array([text("device"), bytes(device(&B))]);
    let sig = crypto::sign(
        &B,
        &array([
            text("ararat-sync/v1/roster"),
            statement.clone(),
            signer.clone(),
        ]),
    );
    roster.push(encode(&array([statement, signer, bytes(sig)])));
    let epoch =
        Epoch::verify_roster(&roster, GROUP, GENERATION, crypto::public_key(&A), &CONTENT).unwrap();
    assert_eq!(
        epoch
            .open_roster_handoff(&candidate, &recipient_sec, &handoff)
            .unwrap()[1],
        CONTENT
    );
    let other_box = crypto::seal_handoff(
        HandoffScope {
            group: GROUP,
            epoch: 1,
            revision: 3,
            device: candidate,
            prior_roster: prior,
            recipient: recipient_pub,
        },
        &[[53; 32], [0; 32], crypto::public_key(&A)],
    )
    .unwrap();
    assert!(
        epoch
            .open_roster_handoff(&candidate, &recipient_sec, &other_box)
            .is_err()
    );
}

#[test]
fn golden_nested_archive_and_restore_carry_the_root_and_one_root_stamp() {
    let data: Json = serde_json::from_str(include_str!("fixtures/sync-v1/logs.json")).unwrap();
    for (case, archived) in [
        ("archive-nested-root", true),
        ("restore-nested-root", false),
    ] {
        let fixture = &data[case];
        let bytes = unhex_vec(fixture["hex"].as_str().unwrap());
        let log = Log::parse(&decode(&bytes, LOG_LIMIT).unwrap()).unwrap();
        assert_eq!(encode(&log.value()), bytes);
        assert_eq!(log.operations.len(), if archived { 1 } else { 2 });
        let root = &log.operations[0];
        assert_eq!(root.key, Key::v1("item_place", "outer"));
        assert_eq!(root.verb, Verb::Put);
        let place: Json = serde_json::from_slice(root.body.as_deref().unwrap()).unwrap();
        assert_eq!(place["state"] == "archived", archived);
        assert!(place.get("kind").is_none() && place.get("title").is_none());
        if !archived {
            assert_eq!(log.operations[1].key, Key::v1("last_selected", "outer"));
        }
    }
}

#[test]
fn a_put_only_sends_the_changed_field() {
    let cases: Json = serde_json::from_str(include_str!("fixtures/sync-v1/records.json")).unwrap();
    for (kind, field, value, expected) in [
        ("space", "title", json!("Work"), "space_title"),
        ("space", "icon", json!("W"), "space_icon"),
        ("space", "order", json!("W"), "space_order"),
        ("space", "profile", json!("05".repeat(16)), "space_profile"),
        ("item", "title", json!("Mine"), "item_title"),
        ("routing_rule", "order", json!("W"), "rule_order"),
        (
            "routing_rule",
            "conditions",
            json!([{"style":"Contains","text":"new.test"}]),
            "rule_conditions",
        ),
    ] {
        let case = cases
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["kind"] == kind)
            .unwrap();
        let before = case["json"].as_str().unwrap().as_bytes();
        let mut row: Json = serde_json::from_slice(before).unwrap();
        row[field] = value;
        let id = case["id"].as_str().unwrap();
        let op = Operation {
            key: Key::v1(kind, id),
            verb: Verb::Put,
            body: Some(serde_json::to_vec(&row).unwrap()),
        };
        let fields = records::expand(&op, Some(before)).unwrap();
        assert_eq!(fields.len(), 1, "{expected}");
        assert_eq!(fields[0].key, Key::v1(expected, id));
        assert_eq!(fields[0].verb, Verb::Put);
    }
}
