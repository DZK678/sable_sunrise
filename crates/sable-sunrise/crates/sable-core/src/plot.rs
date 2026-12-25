//! The plot grid ("shipyard"): where the server keeps the blocks of every sub-level.
//!
//! Java: `api/sublevel/SubLevelContainer.java` and `sublevel/plot/LevelPlot.java`.
//!
//! Plots start 20,480,000 blocks from the origin, where neighbouring `f32` values are two blocks
//! apart. Subtract a plot-space origin in `f64` before narrowing any plot position to `f32`.

/// Chunks along one side of a plot, as a power of two.
pub const LOG_PLOT_CHUNKS: u32 = 7;
/// Chunks along one side of a plot.
pub const PLOT_CHUNKS: i32 = 1 << LOG_PLOT_CHUNKS;
/// Plots along one side of the grid.
pub const GRID_SIDE: i32 = 128;
/// The global plot index, on both axes, of the grid's first plot.
pub const GRID_ORIGIN: i32 = 10_000;

/// A plot's position in the grid, each axis in `0..GRID_SIDE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlotCoord {
    x: i32,
    z: i32,
}

impl PlotCoord {
    /// `None` outside the grid.
    pub fn new(x: i32, z: i32) -> Option<Self> {
        let grid = 0..GRID_SIDE;
        (grid.contains(&x) && grid.contains(&z)).then_some(Self { x, z })
    }

    /// The plot that holds a chunk, or `None` for a chunk outside the grid.
    pub fn from_chunk(chunk_x: i32, chunk_z: i32) -> Option<Self> {
        Self::new(
            (chunk_x >> LOG_PLOT_CHUNKS) - GRID_ORIGIN,
            (chunk_z >> LOG_PLOT_CHUNKS) - GRID_ORIGIN,
        )
    }

    /// Reads the packed form Sable's packets use: `ChunkPos.asLong(x, z)`, `x` in the low half.
    pub fn from_wire(packed: i64) -> Option<Self> {
        // Truncation is the point: each half is one `i32`.
        Self::new(packed as i32, (packed >> 32) as i32)
    }

    /// The packed form Sable's packets use.
    pub fn to_wire(self) -> i64 {
        i64::from(self.x) | (i64::from(self.z) << 32)
    }

    /// The chunk at the plot's lowest corner, as `[x, z]`.
    pub fn min_chunk(self) -> [i32; 2] {
        [self.x, self.z].map(|axis| (axis + GRID_ORIGIN) << LOG_PLOT_CHUNKS)
    }
}

/// The blocks a sub-level fills, in plot space. Both corners are inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    min: [i32; 3],
    max: [i32; 3],
}

impl Bounds {
    /// `None` when `max` is below `min` on any axis, which is how Sable writes "no blocks".
    pub fn new(min: [i32; 3], max: [i32; 3]) -> Option<Self> {
        let filled = min.iter().zip(&max).all(|(min, max)| min <= max);
        filled.then_some(Self { min, max })
    }

    /// The lowest block.
    pub fn min(self) -> [i32; 3] {
        self.min
    }

    /// The highest block.
    pub fn max(self) -> [i32; 3] {
        self.max
    }

    /// The blocks that are in both.
    pub fn overlap(self, other: Self) -> Option<Self> {
        let axes = [0, 1, 2];
        Self::new(
            axes.map(|axis| self.min[axis].max(other.min[axis])),
            axes.map(|axis| self.max[axis].min(other.max[axis])),
        )
    }

    /// Every block, x first.
    pub fn blocks(self) -> impl Iterator<Item = [i32; 3]> {
        let Self { min, max } = self;
        let layers = (min[1]..=max[1]).flat_map(move |y| (min[2]..=max[2]).map(move |z| (y, z)));
        layers.flat_map(move |(y, z)| (min[0]..=max[0]).map(move |x| [x, y, z]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_plot_starts_at_block_20_480_000() {
        let first = PlotCoord::new(0, 0).unwrap();
        assert_eq!(first.min_chunk(), [1_280_000, 1_280_000]);
        assert_eq!(first.min_chunk()[0] * 16, 20_480_000);
    }

    #[test]
    fn chunks_map_to_the_plot_that_holds_them() {
        let plot = PlotCoord::new(3, 127).unwrap();
        let [x, z] = plot.min_chunk();
        let last = PLOT_CHUNKS - 1;
        assert_eq!(PlotCoord::from_chunk(x, z), Some(plot));
        assert_eq!(PlotCoord::from_chunk(x + last, z + last), Some(plot));
        assert_eq!(PlotCoord::from_chunk(x - 1, z), PlotCoord::new(2, 127));
        assert_eq!(PlotCoord::from_chunk(x, z + PLOT_CHUNKS), None);
    }

    #[test]
    fn ordinary_chunks_are_not_in_the_grid() {
        for chunk in [0, -1, 1_279_999, 1_296_384, i32::MIN, i32::MAX] {
            assert_eq!(PlotCoord::from_chunk(chunk, 1_280_000), None);
        }
    }

    #[test]
    fn the_packed_form_keeps_x_in_the_low_half() {
        let plot = PlotCoord::new(5, 9).unwrap();
        assert_eq!(plot.to_wire(), 0x0000_0009_0000_0005);
        assert_eq!(PlotCoord::from_wire(0x0000_0009_0000_0005), Some(plot));
        assert_eq!(PlotCoord::from_wire(-1), None);
        assert_eq!(PlotCoord::from_wire(128), None);
    }

    #[test]
    fn bounds_hold_at_least_one_block() {
        let one = Bounds::new([1, 2, 3], [1, 2, 3]).unwrap();
        assert_eq!((one.min(), one.max()), ([1, 2, 3], [1, 2, 3]));
        assert_eq!(Bounds::new([0, 0, 0], [5, -1, 5]), None);
        // `BoundingBox3i.EMPTY`.
        assert_eq!(Bounds::new([i32::MAX; 3], [i32::MIN; 3]), None);
    }

    #[test]
    fn an_overlap_is_the_blocks_in_both() {
        let bounds = |min, max| Bounds::new(min, max).unwrap();
        let here = bounds([0, 0, 0], [15, 15, 15]);
        let there = bounds([14, -3, 15], [20, 0, 15]);
        let both = here.overlap(there).unwrap();
        assert_eq!(both, bounds([14, 0, 15], [15, 0, 15]));
        assert!(both.blocks().eq([[14, 0, 15], [15, 0, 15]]));
        assert_eq!(here.overlap(bounds([16, 0, 0], [17, 0, 0])), None);
    }
}
