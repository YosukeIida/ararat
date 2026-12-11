pub mod catchup;
pub mod clock;
pub mod crypto;
pub mod merge;
pub mod pins;
pub mod records;
pub mod roster;
pub mod snapshot;
pub mod transport;
pub mod wire;
pub use store::{Pending, WriterState};
pub(crate) mod store;

pub use crate::storage::StoreError as Error;
pub type Result<T> = std::result::Result<T, Error>;

pub(super) fn invalid(message: &str) -> Error {
    crate::storage::StoreError(message.into())
}
