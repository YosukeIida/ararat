use std::{
    env,
    fs::{File, OpenOptions},
    io::{self, BufRead, IsTerminal, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::PathBuf,
    process::ExitCode,
};

use ararat_core::sync::{
    crypto::public_key,
    membership::{OperatorAction, OperatorStatement},
    setup::{DEFAULT_GENERATION, DEFAULT_ORIGIN},
    transport::base64url,
    wire::{array, bytes, encode},
};
use base64ct::{Base64UrlUnpadded, Encoding};
use rustix::{
    fs::{AtFlags, Mode, OFlags, mkdirat, openat, statat},
    io::Errno,
    process::geteuid,
};
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str = "usage: sync-operator keygen
       sync-operator approve REQUEST [ORIGIN GENERATION]
       sync-operator sign-retire ORIGIN GENERATION GROUP LAST_ROSTER_HASH_OR_null PROOF.cbor";

fn key_file(create: bool) -> Result<File> {
    let home = PathBuf::from(env::var_os("HOME").ok_or("Missing HOME")?);
    if !home.is_absolute() {
        return Err("Expected absolute HOME".into());
    }
    let home = home.canonicalize()?;
    for path in home.ancestors() {
        if path.join(".git").try_exists()? {
            return Err("Keep the operator key outside Git repositories".into());
        }
    }
    let uid = geteuid().as_raw();
    let mut dir = File::open(home)?;
    let meta = dir.metadata()?;
    if meta.uid() != uid || meta.mode() & 0o022 != 0 {
        return Err("Unsafe HOME ownership or permissions".into());
    }
    for name in [".config", "ararat", "operator"] {
        if create {
            match mkdirat(&dir, name, Mode::RWXU) {
                Ok(()) | Err(Errno::EXIST) => (),
                Err(e) => return Err(e.into()),
            }
        }
        dir = openat(
            &dir,
            name,
            OFlags::DIRECTORY | OFlags::NOFOLLOW,
            Mode::empty(),
        )?
        .into();
        let meta = dir.metadata()?;
        if meta.uid() != uid || meta.mode() & 0o022 != 0 {
            return Err("Unsafe operator directory ownership or permissions".into());
        }
        if !matches!(
            statat(&dir, ".git", AtFlags::SYMLINK_NOFOLLOW),
            Err(Errno::NOENT)
        ) {
            return Err("Keep the operator key outside Git repositories".into());
        }
    }
    let flags = if create {
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL
    } else {
        OFlags::RDONLY | OFlags::NONBLOCK
    };
    let file: File = openat(
        &dir,
        "ed25519.seed",
        flags | OFlags::NOFOLLOW,
        Mode::RUSR | Mode::WUSR,
    )?
    .into();
    let meta = file.metadata()?;
    if !meta.is_file() || meta.uid() != uid || meta.nlink() != 1 || meta.mode() & 0o7777 != 0o600 {
        return Err("Expected an owned, private 0600 operator key file".into());
    }
    Ok(file)
}

fn field<const N: usize>(s: &str) -> Result<[u8; N]> {
    let mut value = [0; N];
    if Base64UrlUnpadded::decode(s, &mut value).is_err() || base64url(&value) != s {
        return Err("Expected fixed-width unpadded base64url".into());
    }
    Ok(value)
}

fn confirm(statement: &OperatorStatement) -> Result<()> {
    if statement.kind == OperatorAction::Provision && !io::stdin().is_terminal() {
        return Err("Approve in an interactive terminal.".into());
    }
    let (action, label) = match statement.kind {
        OperatorAction::Provision => ("provision", "Genesis SHA-256"),
        OperatorAction::Retire => ("retire", "Last roster SHA-256"),
    };
    let generation = base64url(&statement.generation);
    let group = base64url(&statement.group);
    let hash = statement
        .roster
        .map_or_else(|| "null".into(), |h| base64url(&h));
    let mut prompt = io::stderr().lock();
    writeln!(
        prompt,
        "Action {action}\nOrigin {}\nGeneration {generation}\nGroup {group}\n{label} {hash}",
        statement.origin
    )?;
    if statement.kind == OperatorAction::Provision {
        writeln!(
            prompt,
            "Check the number in Ararat: {}. Approve? [y/N]",
            statement.approval_number()
        )?;
        return approve_reply(io::stdin().lock());
    }
    let expected = format!("{action} {} {generation} {group} {hash}", statement.origin);
    writeln!(
        prompt,
        "Check every field. Type this line to approve:\n{expected}"
    )?;
    let mut reply = String::new();
    io::stdin()
        .lock()
        .take(expected.len() as u64 + 1)
        .read_line(&mut reply)?;
    if reply.strip_suffix('\n') != Some(&expected) {
        return Err("Operator signature cancelled".into());
    }
    Ok(())
}

fn approve_reply(input: impl BufRead) -> Result<()> {
    let mut reply = String::new();
    input.take(2).read_line(&mut reply)?;
    if reply != "y\n" {
        return Err("Operator signature cancelled".into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn copy_proof(proof: &str) -> io::Result<()> {
    use std::process::{Command, Stdio};
    let mut child = Command::new("/usr/bin/pbcopy")
        .stdin(Stdio::piped())
        .spawn()?;
    let written = child.stdin.take().unwrap().write_all(proof.as_bytes());
    if !child.wait()?.success() {
        return Err(io::Error::other("pbcopy failed"));
    }
    written
}

fn run() -> Result<()> {
    let args = env::args_os()
        .skip(1)
        .map(|s| s.into_string().map_err(|_| USAGE))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let mut seed = Zeroizing::new([0; 32]);
    let (statement, output) = match args.as_slice() {
        ["keygen"] => {
            getrandom::fill(&mut *seed).map_err(|_| "OS randomness unavailable")?;
            let mut key = key_file(true)?;
            key.write_all(&*seed)?;
            key.sync_all()?;
            writeln!(io::stdout(), "{}", base64url(&public_key(&seed)))?;
            return Ok(());
        }
        ["approve", request, deployment @ ..] => {
            let (origin, generation) = match deployment {
                [] => (DEFAULT_ORIGIN, DEFAULT_GENERATION),
                [origin, generation] => (*origin, *generation),
                _ => return Err(USAGE.into()),
            };
            let statement =
                OperatorStatement::provision_request(request, origin, field(generation)?)
                    .map_err(|e| e.0)?;
            (statement, None)
        }
        ["sign-retire", origin, generation, group, hash, output] => {
            let statement = OperatorStatement {
                kind: OperatorAction::Retire,
                origin: (*origin).into(),
                generation: field(generation)?,
                group: field(group)?,
                roster: if *hash == "null" {
                    None
                } else {
                    Some(field(hash)?)
                },
            };
            (
                OperatorStatement::parse(&encode(&statement.value())).map_err(|e| e.0)?,
                Some(output),
            )
        }
        _ => return Err(USAGE.into()),
    };
    confirm(&statement)?;
    let mut key = key_file(false)?;
    if key.metadata()?.len() != 32 {
        return Err("Invalid operator key length".into());
    }
    key.read_exact(&mut *seed)?;
    let proof = encode(&array([statement.value(), bytes(statement.sign(&seed))]));
    if proof.len() > 4096 {
        return Err("Operator proof exceeds the import limit".into());
    }
    let Some(output) = output else {
        let proof = base64url(&proof);
        writeln!(io::stdout(), "{proof}")?;
        #[cfg(target_os = "macos")]
        if copy_proof(&proof).is_err() {
            eprintln!("Could not copy the proof. Copy the output line and paste it in Ararat.");
        }
        return Ok(());
    };
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(output)?;
    file.write_all(&proof)?;
    file.sync_all()?;
    writeln!(
        io::stdout(),
        "{{\"{}\":\"{}\"}}",
        base64url(&statement.group),
        base64url(&proof)
    )?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[test]
fn only_lowercase_y_approves() {
    for reply in ["", "yes\n", "n\n", "Y\n", "y", "y \n", "\n"] {
        assert!(approve_reply(reply.as_bytes()).is_err());
    }
    assert!(approve_reply(b"y\n".as_slice()).is_ok());
}
