# Notices

The Rust code here is original work under the [MIT licence](LICENSE).

## Sable

<https://github.com/ryanhcode/sable>, PolyForm Shield License 1.0.0
(<https://polyformproject.org/licenses/shield/1.0.0>).

Sable's source is read to learn its wire format and behaviour. **No Java code is copied or translated line by line.**
The exception, decided in DECISIONS.md D-09, is single numeric constants and short formulas without which the client
would visibly disagree with the server, such as collision tolerances and interpolation smoothing. Each one:

1. has a comment naming the Java file it comes from, and
2. is listed here when it is added.

| Value | Rust location | Java source (under `common/src/main/java/dev/ryanhcode/sable/`) |
|---|---|---|
| Snapshots: 6 ticks kept, 1 tick extended | `sable-core/src/snapshot.rs` | `network/client/SubLevelSnapshotInterpolator.java` |
| Playback: 1.5 ticks behind, 1.5 ticks ahead at most, 5% speed correction | `sable-core/src/playback.rs` | `network/client/ClientSableInterpolationState.java`, `SableClientConfig.java` |
| Collision: 40° is the steepest ground, 8 substeps, 0.01 blocks down to the ground | `sable-core/src/collision.rs` | `sublevel/entity_collision/SubLevelCollisionConstants.java`, `SubLevelEntityCollision.java` |
| Drag on the velocity that a sub-level gave: 0.99, 0.7, 0.8, 0.6, 0.9; stops below 0.01 | `sable-core/src/walker.rs` | `mixin/entity/entity_sublevel_collision/LivingEntityMixin.java` |
| Headroom: the box that must fit is 0.1 blocks narrower than the player | `sable-core/src/collision.rs` | `mixinhelpers/CanFallAtleastHelper.java` |
| Sneaking: a motion over an edge gets shorter by 0.05 blocks at a time | `sable-core/src/collision.rs` | `mixin/entity/entity_sublevel_collision/PlayerMixin.java` |
| Outside view: 1.75 halves of the sub-level's size away, up to 4 more, 0.725 of the way in a tick, 0.2 for one step of the wheel | `sable-core/src/seat.rs` | `mixin/camera/camera_zoom/CameraMixin.java`, `SableClientConfig.java` |
| Plot grid: 128×128 plots, 128-chunk plots, origin index 10000 | `sable-core/src/plot.rs` | `api/sublevel/SubLevelContainer.java` |

## sable-companion

<https://github.com/ryanhcode/sable-companion>, MIT, © 2026 RyanHCode. The reference for pose maths. Code adapted from it
must keep its copyright notice here.

No code from it is included yet.

## sunrise-neoforge-bridge

<https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge>, MIT. Used as a separate mod at run time, not
included.

## Sunrise

<https://github.com/sunrise-org/sunrise>, PolyForm Shield License 1.0.0 with additional terms that allow mods under any
licence. Used through its mod SDK, not included.
