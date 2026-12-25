//! Keeps the chunks of plots, which are far outside the view distance.
//!
//! `src/mixins/announce_plot_chunks.rs` calls the functions that take a connection. It writes what
//! they return into the stream of received packets (DECISIONS.md, D-18).

use sable_core::chunks::{Chunk, PlotChunks};
use std::sync::{Mutex, MutexGuard, PoisonError};

// The number of the newest connection, and its chunks. This is not part of `Connection`, because
// chunks can be received together with the login, before the game handles it.
static CHUNKS: Mutex<Option<(u64, PlotChunks)>> = Mutex::new(None);

fn chunks() -> MutexGuard<'static, Option<(u64, PlotChunks)>> {
    CHUNKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `change` on the chunks of a connection. Does nothing for one that is not the newest.
fn of_connection<T: Default>(connection: u64, change: impl FnOnce(&mut PlotChunks) -> T) -> T {
    let mut newest = chunks();
    let is_older = |(number, _): &(u64, PlotChunks)| *number < connection;
    if newest.as_ref().is_none_or(is_older) {
        *newest = Some((connection, PlotChunks::default()));
    }
    match &mut *newest {
        Some((number, chunks)) if *number == connection => change(chunks),
        _ => T::default(),
    }
}

/// These chunks were received. Returns those that the game must be told to keep.
pub fn expect(connection: u64, received: Vec<Chunk>) -> Vec<Chunk> {
    if received.is_empty() {
        return received;
    }
    let keep = |chunks: &mut PlotChunks| {
        let received = received.into_iter();
        received.filter(|chunk| chunks.expect(*chunk)).collect()
    };
    of_connection(connection, keep)
}

/// The chunks that the game must be told to drop.
pub fn take_dropped(connection: u64) -> Vec<Chunk> {
    of_connection(connection, PlotChunks::take_dropped)
}

/// The game has a chunk now.
pub(crate) fn arrived(chunk: Chunk, owned: bool) {
    if let Some((_, chunks)) = &mut *chunks() {
        chunks.arrived(chunk, owned);
    }
}

/// The sub-level that these chunks belong to has gone.
pub(crate) fn drop_all(gone: Vec<Chunk>) {
    if let Some((_, chunks)) = &mut *chunks() {
        chunks.drop_all(gone);
    }
}
