use std::{
    fs,
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::{Command, Output, Stdio},
};

use ararat_core::sync::{
    crypto::public_key,
    membership::{Genesis, OperatorAction, OperatorStatement},
    setup::{
        DEFAULT_GENERATION, DEFAULT_OPERATOR, DEFAULT_ORIGIN as ORIGIN, PairingLink, decode_text,
    },
    transport::base64url,
    wire::{array, bytes, encode, hex},
};
use tempfile::tempdir;

const KEY: &str = ".config/ararat/operator/ed25519.seed";

fn run(home: &Path, args: &[&str], reply: &str, success: bool) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sync-operator"))
        .current_dir(home)
        .env("HOME", home)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if !reply.is_empty() {
        writeln!(child.stdin.take().unwrap(), "{reply}").unwrap();
    }
    let output = child.wait_with_output().unwrap();
    if let Ok(seed) = fs::read(home.join(KEY)) {
        for stream in [&output.stdout, &output.stderr] {
            for secret in [
                &seed[..],
                hex(&seed).as_bytes(),
                base64url(&seed).as_bytes(),
            ] {
                assert!(!stream.windows(secret.len()).any(|w| w == secret));
            }
        }
    }
    assert_eq!(output.status.success(), success);
    if !success {
        assert!(output.stdout.is_empty());
    }
    output
}

#[test]
fn operator_proofs_bind_the_deployment_group_action_and_roster() {
    let home = tempdir().unwrap();
    let dir = home.path();
    let generated = run(dir, &["keygen"], "", true);
    let seed: [u8; 32] = fs::read(dir.join(KEY)).unwrap().try_into().unwrap();
    let public = public_key(&seed);
    assert_eq!(
        generated.stdout,
        format!("{}\n", base64url(&public)).as_bytes()
    );
    assert!(generated.stderr.is_empty());
    assert_eq!(
        fs::metadata(dir.join(KEY)).unwrap().permissions().mode() & 0o777,
        0o600
    );
    run(dir, &["keygen"], "", false);
    assert!(fs::read(dir.join(KEY)).unwrap() == seed);

    let genesis = Genesis::generate(ORIGIN.into(), [7; 16]).unwrap();
    let request = genesis.request;
    let generation = base64url(&request.generation);
    let group = base64url(&request.group);
    let encoded = base64url(&encode(&request.value()));
    let parsed =
        OperatorStatement::provision_request(&encoded, ORIGIN, request.generation).unwrap();
    assert_eq!(parsed.approval_number(), request.approval_number());
    assert_eq!(parsed.approval_number().len(), 8);
    let proof = base64url(&encode(&array([parsed.value(), bytes(parsed.sign(&seed))])));
    let proof = decode_text(&proof).unwrap();
    let signature = request.import_signature(&public, &proof).unwrap();
    request.verify(&public, &signature).unwrap();
    assert!(
        request
            .import_signature(&public_key(&[45; 32]), &proof)
            .is_err()
    );

    for (roster, name) in [(None, "absent"), (Some([9; 32]), "present")] {
        let retire = OperatorStatement {
            kind: OperatorAction::Retire,
            roster,
            ..request.clone()
        };
        let last = roster.map_or_else(|| "null".into(), |h| base64url(&h));
        let args = ["sign-retire", ORIGIN, &generation, &group, &last, name];
        let signed = run(
            dir,
            &args,
            &format!("retire {ORIGIN} {generation} {group} {last}"),
            true,
        );
        let notice = fs::read(dir.join(name)).unwrap();
        let signature = retire.import_signature(&public, &notice).unwrap();
        retire.verify(&public, &signature).unwrap();
        assert!(request.import_signature(&public, &notice).is_err());
        assert!(request.verify(&public, &signature).is_err());
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&signed.stdout).unwrap(),
            serde_json::json!({&group: base64url(&notice)})
        );
    }
    for changed in [
        OperatorStatement {
            origin: "https://other.example.test".into(),
            ..request.clone()
        },
        OperatorStatement {
            generation: [8; 16],
            ..request.clone()
        },
        OperatorStatement {
            group: [8; 16],
            ..request.clone()
        },
        OperatorStatement {
            roster: Some([8; 32]),
            ..request.clone()
        },
    ] {
        assert!(changed.import_signature(&public, &proof).is_err());
        assert!(changed.verify(&public, &signature).is_err());
    }
}

#[test]
fn invalid_requests_and_unconfirmed_fields_produce_no_proof() {
    let home = tempdir().unwrap();
    let dir = home.path();
    run(dir, &["keygen"], "", true);
    let request = Genesis::generate(ORIGIN.into(), [7; 16]).unwrap().request;
    let raw = encode(&request.value());
    let generation = base64url(&request.generation);
    let group = base64url(&request.group);
    let encoded = base64url(&raw);
    for args in [
        vec!["approve", &encoded],
        vec![
            "approve",
            &encoded,
            "https://other.example.test",
            &generation,
        ],
        vec!["approve", &encoded, ORIGIN, "a"],
    ] {
        let error = String::from_utf8(run(dir, &args, "", false).stderr).unwrap();
        assert!(!error.contains("terminal"));
    }
    let retire = OperatorStatement {
        kind: OperatorAction::Retire,
        ..request.clone()
    };
    for malformed in [
        [raw.as_slice(), &[0]].concat(),
        [&[0x98, 5], &raw[1..]].concat(),
        raw[..raw.len() - 1].to_vec(),
        vec![0; 4097],
        encode(&retire.value()),
        encode(
            &OperatorStatement {
                roster: None,
                ..request
            }
            .value(),
        ),
    ] {
        let output = run(
            dir,
            &["approve", &base64url(&malformed), ORIGIN, &generation],
            "",
            false,
        );
        assert!(
            !String::from_utf8(output.stderr)
                .unwrap()
                .contains("terminal")
        );
    }
    let retire_args = ["sign-retire", ORIGIN, &generation, &group, "null", "proof"];
    run(dir, &retire_args, "yes", false);
    for (index, invalid) in [
        (1, "https://ararat-sync.iodine2.net/"),
        (2, "a"),
        (3, "a"),
        (4, "NULL"),
    ] {
        let mut args = retire_args;
        args[index] = invalid;
        let rejected = run(dir, &args, "", false);
        assert!(
            !String::from_utf8(rejected.stderr)
                .unwrap()
                .contains("approve")
        );
    }
    let args = retire_args;
    let reply = format!("retire {ORIGIN} {generation} {group} null");
    let key = dir.join(KEY);
    fs::set_permissions(&key, fs::Permissions::from_mode(0o644)).unwrap();
    run(dir, &args, &reply, false);
    fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
    fs::hard_link(&key, dir.join("linked")).unwrap();
    run(dir, &args, &reply, false);
    fs::remove_file(dir.join("linked")).unwrap();
    fs::rename(&key, dir.join("original")).unwrap();
    symlink(dir.join("original"), &key).unwrap();
    run(dir, &args, &reply, false);
    fs::remove_file(&key).unwrap();
    fs::write(&key, [1; 31]).unwrap();
    fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
    run(dir, &args, &reply, false);
    assert!(!dir.join("proof").exists());
}

#[test]
fn keygen_refuses_worktrees_and_redirected_directories() {
    let home = tempdir().unwrap();
    let dir = home.path();
    let repo = dir.join("repo");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join(".git"), "gitdir: elsewhere").unwrap();
    run(&repo, &["keygen"], "", false);
    symlink(&repo, dir.join(".config")).unwrap();
    run(dir, &["keygen"], "", false);
    assert!(!repo.join(".config").exists());
    assert!(!repo.join("ararat").exists());
}

#[test]
fn approve_refuses_piped_confirmation() {
    let home = tempdir().unwrap();
    let request = Genesis::generate(ORIGIN.into(), [7; 16]).unwrap().request;
    let custom = base64url(&encode(&request.value()));
    let generation = base64url(&request.generation);
    let default = OperatorStatement {
        generation: decode_text(DEFAULT_GENERATION).unwrap().try_into().unwrap(),
        ..request
    };
    let encoded = base64url(&encode(&default.value()));
    for args in [
        vec!["approve", &encoded],
        vec!["approve", &custom, ORIGIN, &generation],
    ] {
        let output = run(home.path(), &args, "y", false);
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("terminal")
        );
    }
}

#[test]
fn pairing_link_carries_the_server_and_invitation_without_the_code() {
    let operator = decode_text(DEFAULT_OPERATOR).unwrap().try_into().unwrap();
    for origin in [ORIGIN, "https://other.example.test:8443"] {
        let invite = PairingLink {
            origin: origin.into(),
            generation: [9; 16],
            operator,
            rendezvous: [1; 16],
        };
        let link = invite.link();
        let parsed = PairingLink::parse(&link).unwrap();
        assert_eq!(parsed.origin, origin);
        assert_eq!(parsed.generation, invite.generation);
        assert!(parsed.operator == operator);
        assert_eq!(parsed.rendezvous, invite.rendezvous);
        for broken in [
            "ararat-sync:AAAAAAAAAAAAAAAAAAAAAA",
            &link[1..],
            &link[..link.len() - 1],
            &format!("{link}="),
            &format!("{link}#code"),
        ] {
            assert!(PairingLink::parse(broken).is_err());
        }
        let unsafe_link = PairingLink {
            origin: "https://example.org/path".into(),
            ..invite
        };
        assert!(PairingLink::parse(&unsafe_link.link()).is_err());
    }
}

#[test]
fn pairing_links_reject_origins_that_can_hide_their_server() {
    let link = |origin: &str| {
        PairingLink {
            origin: origin.into(),
            generation: [9; 16],
            operator: decode_text(DEFAULT_OPERATOR).unwrap().try_into().unwrap(),
            rendezvous: [1; 16],
        }
        .link()
    };
    for origin in [
        "http://ararat-sync.iodine2.net",
        "https://ararat-sync.iodine2.net@evil.example",
        "https://user:word@evil.example",
        "https://evil.example/",
        "https://evil.example?q",
        "https://evil.example#q",
        "https://evil.example:443",
        "https://EVIL.example",
        "https://例え.example",
        "https://evil.example\n",
        "https://evil\t.example",
        "https://evil\u{202e}.example",
        "https://evil\0.example",
        "https://evil .example",
        " https://evil.example",
        "file:///etc/passwd",
        "",
    ] {
        assert!(PairingLink::parse(&link(origin)).is_err(), "{origin:?}");
    }
    let long = format!("https://{}.example", "a".repeat(5000));
    assert!(PairingLink::parse(&link(&long)).is_err());
    let valid = link(ORIGIN);
    assert!(PairingLink::parse(&format!("{}\n{}", &valid[..40], &valid[40..])).is_err());
}
