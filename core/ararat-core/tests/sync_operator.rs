use std::{
    fs,
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::{Command, Output, Stdio},
};

use ararat_core::sync::{
    crypto::{digest, public_key},
    membership::{Genesis, OperatorAction, OperatorStatement},
    transport::base64url,
    wire::{encode, hex},
};
use tempfile::tempdir;

const ORIGIN: &str = "https://ararat-sync.iodine2.net";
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
    let hash = base64url(&digest(&genesis.roster));
    fs::write(dir.join("request"), encode(&request.value())).unwrap();
    let args = ["sign-provision", ORIGIN, &generation, "request", "proof"];
    let reply = format!("provision {ORIGIN} {generation} {group} {hash}");
    let signed = run(dir, &args, &reply, true);
    assert!(signed.stdout.is_empty());
    assert!(String::from_utf8(signed.stderr).unwrap().contains(&reply));
    let proof = fs::read(dir.join("proof")).unwrap();
    let signature = request.import_signature(&public, &proof).unwrap();
    request.verify(&public, &signature).unwrap();
    assert!(
        request
            .import_signature(&public_key(&[45; 32]), &proof)
            .is_err()
    );
    run(dir, &args, &reply, false);
    assert_eq!(fs::read(dir.join("proof")).unwrap(), proof);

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
    let hash = base64url(&request.roster.unwrap());
    let reply = format!("provision {ORIGIN} {generation} {group} {hash}");
    let args = ["sign-provision", ORIGIN, &generation, "request", "proof"];
    let path = dir.join("request");
    fs::write(&path, &raw).unwrap();
    for rejected in ["", "yes", &reply.replace(&hash, &base64url(&[0; 32]))] {
        run(dir, &args, rejected, false);
    }
    for (index, wrong) in [
        (1, "https://other.example.test"),
        (2, &*base64url(&[8; 16])),
        (2, &format!("{generation}=")),
    ] {
        let mut wrong_args = args;
        wrong_args[index] = wrong;
        assert!(
            !String::from_utf8(run(dir, &wrong_args, &reply, false).stderr)
                .unwrap()
                .contains("approve")
        );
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
        fs::write(&path, malformed).unwrap();
        assert!(
            !String::from_utf8(run(dir, &args, &reply, false).stderr)
                .unwrap()
                .contains("approve")
        );
    }
    let retire_args = ["sign-retire", ORIGIN, &generation, &group, "null", "proof"];
    run(dir, &retire_args, &reply, false);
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
    fs::write(&path, raw).unwrap();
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
