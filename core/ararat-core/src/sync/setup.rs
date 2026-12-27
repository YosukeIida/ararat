use base64ct::{Base64UrlUnpadded, Encoding};

use super::{
    Result,
    crypto::digest,
    invalid,
    membership::{OperatorAction, OperatorStatement},
    transport::{base64url, validate_origin},
    wire::*,
};

pub const DEFAULT_ORIGIN: &str = "https://ararat-sync.iodine2.net";
pub const DEFAULT_GENERATION: &str = "RnDk0yCloqEok7QnDsFYqg";
pub const DEFAULT_OPERATOR: &str = "9xh_gOMgx2WgwLqmdMXVKHe79mvaI3B4qrH7Bzx2Jg4";

pub fn decode_text(input: &str) -> Result<Vec<u8>> {
    let mut buffer = [0; 4096];
    let raw =
        Base64UrlUnpadded::decode(input, &mut buffer).map_err(|_| invalid("Invalid sync text"))?;
    if base64url(raw) != input {
        return Err(invalid("Invalid sync text"));
    }
    Ok(raw.to_vec())
}

impl OperatorStatement {
    pub fn approval_number(&self) -> String {
        let hash = digest(&encode(&self.value()));
        let n = u32::from_be_bytes(hash[..4].try_into().unwrap()) % 100_000_000;
        format!("{n:08}")
    }

    pub fn provision_request(input: &str, origin: &str, generation: Group) -> Result<Self> {
        let raw = decode_text(input)?;
        let statement = Self::parse(&raw)?;
        if statement.kind != OperatorAction::Provision
            || statement.origin != origin
            || statement.generation != generation
            || encode(&statement.value()) != raw
        {
            return Err(invalid(
                "Provisioning request does not match the expected deployment or encoding",
            ));
        }
        Ok(statement)
    }
}

const PREFIX: &str = "ararat-sync:pair/";

pub struct PairingLink {
    pub origin: String,
    pub generation: Group,
    pub operator: Device,
    pub rendezvous: Group,
}

impl PairingLink {
    pub fn link(&self) -> String {
        let raw = encode(&array([
            text(&self.origin),
            bytes(self.generation),
            bytes(self.operator),
            bytes(self.rendezvous),
        ]));
        format!("{PREFIX}{}", base64url(&raw))
    }

    pub fn parse(link: &str) -> Result<Self> {
        let input = link
            .strip_prefix(PREFIX)
            .ok_or_else(|| invalid("Invalid pairing link"))?;
        let value = decode(&decode_text(input)?, 4096)?;
        let [origin, generation, operator, rendezvous] = tuple(&value)?;
        let origin = string(origin)?;
        validate_origin(origin)?;
        Ok(Self {
            origin: origin.into(),
            generation: fixed(generation)?,
            operator: fixed(operator)?,
            rendezvous: fixed(rendezvous)?,
        })
    }
}
