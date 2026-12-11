use std::{
    env, fs,
    io::{self, Write},
    process::ExitCode,
};

use ararat_core::sync::{
    membership::OperatorStatement,
    wire::{array, bytes, decode, encode, hex, unhex},
};
use zeroize::Zeroizing;

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [request_path, key_path] = args.as_slice() else {
        return Err("usage: sync-operator REQUEST.cbor OFFLINE-KEY.hex > SIGNED.cbor".into());
    };
    let request = fs::read(request_path)?;
    let statement = OperatorStatement::parse(&request).map_err(|e| e.0)?;
    let mut prompt = io::stderr().lock();
    writeln!(prompt, "{:?} at {}", statement.kind, statement.origin)?;
    writeln!(prompt, "Deployment {}", hex(&statement.generation))?;
    writeln!(prompt, "Group {}", hex(&statement.group))?;
    writeln!(
        prompt,
        "Roster {}",
        statement
            .roster
            .map_or_else(|| "absent".into(), |value| hex(&value))
    )?;
    let confirmation = format!("sign {}", hex(&ararat_core::sync::crypto::digest(&request)));
    writeln!(prompt, "Type {confirmation} to approve")?;
    let mut reply = String::new();
    io::stdin().read_line(&mut reply)?;
    if reply.trim() != confirmation {
        return Err("Operator signature cancelled".into());
    }
    let encoded_key = Zeroizing::new(fs::read_to_string(key_path)?);
    let key = Zeroizing::new(
        unhex::<32>(encoded_key.trim()).map_err(|_| "Invalid operator signing key")?,
    );
    let value = decode(&request, 4096).map_err(|e| e.0)?;
    let signature = statement.sign(&key);
    io::stdout().write_all(&encode(&array([value, bytes(signature)])))?;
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
