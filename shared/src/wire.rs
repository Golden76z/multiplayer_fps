//! Binary (de)serialization for UDP payloads. Isolated here so the rest of the
//! codebase never touches bincode directly (easy to swap the format later).

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::proto::{ClientMsg, Header, ServerMsg};

/// Maximum UDP payload we ever emit. Kept under a typical 1500-byte MTU minus
/// IP/UDP headers, so datagrams are not fragmented. See PLAN.md.
pub const MAX_PACKET: usize = 1200;

pub fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, bincode::Error> {
    bincode::serialize(value)
}

pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, bincode::Error> {
    bincode::deserialize(bytes)
}

/// Encode a full client packet: header followed by the message.
pub fn encode_client(header: &Header, msg: &ClientMsg) -> Result<Vec<u8>, bincode::Error> {
    encode(&(header, msg))
}

/// Encode a full server packet: header followed by the message.
pub fn encode_server(header: &Header, msg: &ServerMsg) -> Result<Vec<u8>, bincode::Error> {
    encode(&(header, msg))
}

pub fn decode_client(bytes: &[u8]) -> Result<(Header, ClientMsg), bincode::Error> {
    decode(bytes)
}

pub fn decode_server(bytes: &[u8]) -> Result<(Header, ServerMsg), bincode::Error> {
    decode(bytes)
}
