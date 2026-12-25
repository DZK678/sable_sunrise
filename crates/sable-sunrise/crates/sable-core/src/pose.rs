//! The six-degrees-of-freedom pose of a sub-level.
//!
//! Only the data is here; the transforms are the M2 pose tasks in `TODO.md`.

/// Places a sub-level's plot-space blocks in the world.
///
/// `world = orientation * (local - rotation_point) + position`. Sable also has a scale, which its
/// pose codec never sends, so it is always one on a client.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// World position of `rotation_point`, in blocks.
    pub position: [f64; 3],
    /// Unit quaternion as `[x, y, z, w]`.
    pub orientation: [f64; 4],
    /// The plot-space point the sub-level turns about, in blocks.
    pub rotation_point: [f64; 3],
}

impl Pose {
    /// Leaves every point where it is.
    pub const IDENTITY: Self = Self {
        position: [0.0; 3],
        orientation: [0.0, 0.0, 0.0, 1.0],
        rotation_point: [0.0; 3],
    };
}
