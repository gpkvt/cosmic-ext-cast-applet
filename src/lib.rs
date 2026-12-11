//! In-process Google Cast discovery and screen-sharing session control.

mod cast;
mod discovery;
mod session;
mod stream;

pub use session::{CastSession, ReceiverInfo, Status};
