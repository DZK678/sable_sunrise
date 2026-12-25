//! Which plot chunks the game keeps, though they are far outside the view distance.
//!
//! Sunrise keeps a list of such chunks and changes it when a message in the stream of packets says
//! so. This decides what those messages say. A message is written when a packet is received, and
//! handled in order with the packets, which can be some frames later. So a chunk that is on its way
//! is never dropped: the message to drop it would overtake it.

use crate::plot::PlotCoord;
use std::collections::HashSet;

/// Most chunks to keep at once. Sunrise closes the connection when there are more
/// (`viewed_levels::MAX_COLUMNS`).
pub const MAX_CHUNKS: usize = 4489;

/// A chunk's position, `(x, z)`.
pub type Chunk = (i32, i32);

/// The plot chunks of one connection.
#[derive(Clone, Debug, Default)]
pub struct PlotChunks {
    /// The game was told to keep these.
    kept: HashSet<Chunk>,
    /// Those that the game has not handled yet.
    arriving: HashSet<Chunk>,
    /// Those to drop.
    dropped: HashSet<Chunk>,
}

impl PlotChunks {
    /// A chunk was received. Returns whether to tell the game to keep it, before it gets there.
    pub fn expect(&mut self, chunk: Chunk) -> bool {
        let fits = self.kept.len() < MAX_CHUNKS || self.kept.contains(&chunk);
        if !fits || PlotCoord::from_chunk(chunk.0, chunk.1).is_none() {
            return false;
        }
        self.kept.insert(chunk);
        self.arriving.insert(chunk);
        true
    }

    /// The game has a chunk now. It is `owned` if a sub-level is in its plot.
    pub fn arrived(&mut self, chunk: Chunk, owned: bool) {
        self.arriving.remove(&chunk);
        if owned {
            self.dropped.remove(&chunk);
        } else {
            self.drop_all([chunk]);
        }
    }

    /// The sub-level that these chunks belong to has gone.
    pub fn drop_all(&mut self, chunks: impl IntoIterator<Item = Chunk>) {
        let kept = chunks.into_iter().filter(|it| self.kept.contains(it));
        self.dropped.extend(kept);
    }

    /// The chunks to tell the game to drop now.
    pub fn take_dropped(&mut self) -> Vec<Chunk> {
        let arriving = &self.arriving;
        let gone: Vec<_> = self.dropped.difference(arriving).copied().collect();
        for chunk in &gone {
            self.dropped.remove(chunk);
            self.kept.remove(chunk);
        }
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plot::PLOT_CHUNKS;

    /// The lowest chunk of the grid.
    const FIRST: Chunk = (1_280_000, 1_280_000);

    #[test]
    fn only_chunks_in_the_grid_are_kept() {
        let mut chunks = PlotChunks::default();
        let (x, z) = FIRST;
        let last = 128 * PLOT_CHUNKS - 1;
        assert!(chunks.expect(FIRST));
        assert!(chunks.expect((x + last, z + last)));
        for outside in [(x - 1, z), (x, z - 1), (x + last + 1, z), (0, 0)] {
            assert!(!chunks.expect(outside));
            chunks.arrived(outside, false);
        }
        assert_eq!(chunks.take_dropped(), []);
    }

    #[test]
    fn a_chunk_goes_once_with_its_sub_level() {
        let mut chunks = PlotChunks::default();
        chunks.expect(FIRST);
        chunks.arrived(FIRST, true);
        assert_eq!(chunks.take_dropped(), []);
        chunks.drop_all([FIRST]);
        assert_eq!(chunks.take_dropped(), [FIRST]);
        assert_eq!(chunks.take_dropped(), []);
        chunks.drop_all([FIRST]);
        assert_eq!(chunks.take_dropped(), []);
    }

    #[test]
    fn a_chunk_that_no_sub_level_wants_goes() {
        let mut chunks = PlotChunks::default();
        chunks.expect(FIRST);
        chunks.arrived(FIRST, false);
        assert_eq!(chunks.take_dropped(), [FIRST]);
    }

    #[test]
    fn a_plot_that_is_used_again_keeps_the_new_chunk() {
        let mut chunks = PlotChunks::default();
        chunks.expect(FIRST);
        chunks.arrived(FIRST, true);
        // The chunk of the next sub-level is received before the last one has gone.
        chunks.expect(FIRST);
        chunks.drop_all([FIRST]);
        assert_eq!(chunks.take_dropped(), []);
        chunks.arrived(FIRST, true);
        assert_eq!(chunks.take_dropped(), []);
    }

    #[test]
    fn a_server_cannot_fill_the_memory() {
        let mut chunks = PlotChunks::default();
        let (x, z) = FIRST;
        let mut kept = 0;
        for dx in 0..PLOT_CHUNKS {
            for dz in 0..PLOT_CHUNKS {
                kept += usize::from(chunks.expect((x + dx, z + dz)));
            }
        }
        assert_eq!(kept, MAX_CHUNKS);
        // One that is kept can still be sent again, and one that goes makes room.
        assert!(chunks.expect(FIRST));
        assert!(!chunks.expect((x - 1 + PLOT_CHUNKS, z)));
        chunks.arrived(FIRST, false);
        assert_eq!(chunks.take_dropped(), [FIRST]);
        assert!(chunks.expect((x - 1 + PLOT_CHUNKS, z)));
    }
}
