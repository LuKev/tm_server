//! The transport owns synchronization. Mutations require exclusive access and
//! broadcasts consume snapshots, so network writes never need a lobby lock.
pub mod clock;
pub mod lobby;
pub mod play;
