pub(crate) mod archive;
pub mod catchup;
pub mod clock;
pub mod crypto;
#[cfg(test)]
#[path = "../../tests/sync_support/http_origin.rs"]
mod http_origin;
pub mod initial;
pub mod merge;
pub mod membership;
pub mod pairing;
pub mod pins;
pub mod records;
pub mod replica;
pub mod roster;
pub mod snapshot;
pub mod transport;
pub mod wire;
pub use store::{InitialRole, Pending, ReviewGroup, ReviewItem, Publication, PublicationStep, WriterState};
pub(crate) mod store;

pub use crate::storage::StoreError as Error;
pub type Result<T> = std::result::Result<T, Error>;

pub(super) fn invalid(message: &str) -> Error {
    crate::storage::StoreError::new(message.into())
}
