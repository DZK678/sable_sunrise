//! From encoded payloads to poses.

use crate::wire_types::{BOUNDS_BYTES, PLOT_BYTES, POSE_BYTES, bounds, plot};
use sable_core::sublevel::{SubLevels, UnknownSubLevel};
use sable_protocol::channel::{self, Channel};
use sable_protocol::{Clientbound, Uuid};

const MS_PER_TICK: f64 = 50.0;

fn receive(
    levels: &mut SubLevels,
    channel: Channel,
    payload: &[&[u8]],
) -> Result<(), UnknownSubLevel> {
    let decoded = Clientbound::decode(channel, &payload.concat());
    decoded.unwrap().unwrap().apply(levels)
}

/// `POSE_BYTES` with another x.
fn pose_at(x: f64) -> Vec<u8> {
    [&x.to_be_bytes()[..], &POSE_BYTES[8..]].concat()
}

/// What the server sends when a sub-level comes into view, without its chunks.
fn start(levels: &mut SubLevels, tick: i32) {
    receive(
        levels,
        channel::START_TRACKING,
        &[
            &PLOT_BYTES,
            &[7; 16],
            &pose_at(0.0),
            &pose_at(1.0),
            &BOUNDS_BYTES,
            b"\x01\x05Barge",
            &tick.to_be_bytes(),
        ],
    )
    .unwrap();
}

/// What the server sends each tick: the clock, then the poses.
fn snapshot(
    levels: &mut SubLevels,
    tick: i32,
    entries: &[(&[u8], f64)],
) -> Result<(), UnknownSubLevel> {
    let ms_since_last = 50_i32.to_be_bytes();
    let tick = tick.to_be_bytes();
    let info: [&[u8]; 3] = [&ms_since_last, &tick, &[0]];
    receive(levels, channel::SNAPSHOT_INFO, &info).unwrap();
    let count = u8::try_from(entries.len()).unwrap();
    let mut payload = [&tick[..], &[count]].concat();
    for (plot, x) in entries {
        payload.extend([*plot, &pose_at(*x)[..], &[0; 24]].concat());
    }
    receive(levels, channel::SNAPSHOT, &[&payload])
}

fn x(levels: &SubLevels) -> f64 {
    levels.get(plot()).unwrap().pose().position[0]
}

#[test]
fn a_sub_level_appears_moves_rests_and_goes() {
    let mut levels = SubLevels::default();
    start(&mut levels, 100);
    let ship = levels.get(plot()).unwrap();
    assert_eq!(ship.id, Uuid(0x0707_0707_0707_0707_0707_0707_0707_0707));
    assert_eq!(ship.name.as_deref(), Some("Barge"));
    assert_eq!(ship.bounds, bounds());
    assert!(!ship.finalized);
    receive(&mut levels, channel::FINALIZE, &[&PLOT_BYTES]).unwrap();
    assert!(levels.get(plot()).unwrap().finalized);

    // It moves a block a tick, and is at x = tick - 99.
    for tick in 101..=120 {
        let entry: (&[u8], f64) = (&PLOT_BYTES, f64::from(tick - 99));
        snapshot(&mut levels, tick, &[entry]).unwrap();
        levels.tick(MS_PER_TICK);
    }
    // Playback is at 120 + 1 - 1.5.
    assert!((x(&levels) - 20.5).abs() < 1e-9);

    receive(&mut levels, channel::STOP_MOVING, &[&PLOT_BYTES]).unwrap();
    for _ in 0..10 {
        levels.tick(MS_PER_TICK);
    }
    assert_eq!(x(&levels), 21.0);

    receive(&mut levels, channel::STOP_TRACKING, &[&PLOT_BYTES]).unwrap();
    assert!(levels.get(plot()).is_none());
}

#[test]
fn an_unknown_plot_in_a_snapshot_does_not_hold_back_the_others() {
    let mut levels = SubLevels::default();
    start(&mut levels, 100);
    let known: (&[u8], f64) = (&PLOT_BYTES, 50.0);
    let unknown: (&[u8], f64) = (&[0; 8], 50.0);
    for tick in 101..=110 {
        let result = snapshot(&mut levels, tick, &[unknown, known, unknown]);
        assert_eq!(result, Err(UnknownSubLevel));
        levels.tick(MS_PER_TICK);
    }
    assert_eq!(x(&levels), 50.0);
}

#[test]
fn names_and_bounds_change() {
    let mut levels = SubLevels::default();
    start(&mut levels, 100);
    let name: [&[u8]; 2] = [&[7; 16], &[0]];
    receive(&mut levels, channel::CHANGE_NAME, &name).unwrap();
    let mut no_blocks = [0x7f, 0xff, 0xff, 0xff].repeat(3);
    no_blocks.extend([0x80, 0, 0, 0].repeat(3));
    let change: [&[u8]; 2] = [&PLOT_BYTES, &no_blocks];
    receive(&mut levels, channel::CHANGE_BOUNDS, &change).unwrap();
    let ship = levels.get(plot()).unwrap();
    assert_eq!((&ship.name, ship.bounds), (&None, None));
}
