use super::sync::{
    Result,
    crypto::Epoch,
    membership::{DeviceKeys, EpochSecrets, Proposal, RecoverySelection},
};

pub fn rotate(epoch: &Epoch, author: &DeviceKeys, selection: RecoverySelection<'_>) -> Result<(Proposal, EpochSecrets)> {
    let (members, _) = Proposal::survivors(epoch, author.candidate()?.id, selection)?;
    let secrets = EpochSecrets::generate()?;
    let (proposal, _) = Proposal::rotation_roster(epoch, &author.signing, &members, &secrets, super::sync::crypto::digest(&epoch.base()), &[])?;
    Ok((proposal, secrets))
}
