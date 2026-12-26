//! The messages of `proto/ntruplus.proto`, which define all file formats.

use prost::Message;

include!(concat!(env!("OUT_DIR"), "/ntruplus.rs"));

/// Decodes a message. Returns `None` if the bytes are not exactly what encoding it gives,
/// so that nothing can be added to a file without being noticed.
pub fn decode<M: Message + Default>(bytes: &[u8]) -> Option<M> {
    let message = M::decode(bytes).ok()?;
    (message.encode_to_vec() == bytes).then_some(message)
}
