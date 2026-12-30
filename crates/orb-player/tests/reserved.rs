//! Task-082: the memory a song's event lists reserve. The DLL takes every node of every list
//! from one pool of `POOL_NODES` nodes (`sub_100142C0`); orb reserves one such pool per song
//! (`orb_engine::seq::Pool`) and one per copy of the tracks the callback hands the UI
//! (`orb_player::Tracks`, three in the triple buffer). This test binary's allocator counts the
//! live bytes of the allocating thread, and the test prints and bounds what a sequencer, a
//! tracks copy and a whole player (its empty song, its three tracks copies, its queues and
//! snapshots) hold.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use common::tables;
use orb_engine::seq::{Event, MERGE_CHUNK, POOL_NODES, Sequencer};
use orb_player::{Player, Tracks};

struct Live;

thread_local! {
    static BYTES: Cell<isize> = const { Cell::new(0) };
}

fn add(n: isize) {
    let _ = BYTES.try_with(|b| b.set(b.get() + n));
}

unsafe impl GlobalAlloc for Live {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        add(l.size() as isize);
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        add(l.size() as isize);
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        add(-(l.size() as isize));
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        add(n as isize - l.size() as isize);
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static A: Live = Live;

/// The bytes `f`'s result holds (allocated by `f` and still live after it).
fn held<T>(f: impl FnOnce() -> T) -> (usize, T) {
    let before = BYTES.with(|b| b.get());
    let v = f();
    ((BYTES.with(|b| b.get()) - before) as usize, v)
}

#[test]
fn a_song_reserves_one_pool() {
    let tables = tables();
    let pool = POOL_NODES * size_of::<Event>();
    let (seq, s) = held(Sequencer::default);
    let (copy, t) = held(Tracks::default);
    let (player, p) = held(|| Player::new(tables.clone(), None));
    println!("one pool {pool} B; Sequencer {seq} B; Tracks {copy} B; Player::new {player} B");
    drop((s, t, p));
    // and the merge's buffer (task-084)
    assert_eq!(
        seq,
        pool + MERGE_CHUNK * size_of::<Event>(),
        "a sequencer holds one pool"
    );
    assert_eq!(copy, pool, "a tracks copy holds one pool");
    // the empty song's pool, the three tracks copies, and the rest (devices, queues, snapshots:
    // 700188 B when measured, task-082; 759748 B on 2026-12-08, with the Master Rack's settings
    // boxed in their command, not inline in each of the queue's 1024 slots, and the sidechain
    // key in the player's own 1024-frame buffers, not in the engine's; 1508900 B on 2026-12-13
    // with the modular Master Rack's memory reserved up front, the four mixers' compensation
    // lines 512 KiB of it, task-213, docs/modular_rack.md 6.5; 3550988 B on 2026-12-26 with
    // lines of 8192 samples for third-party modules, 2.5 MiB with ORB-ClassComp's, task-250;
    // 4637012 B with the lines of its KEY IN and its audio, 1 MiB, and the taps, task-283;
    // 4637396 B on 2026-12-30 with the meters' instance numbers, task-251, so the limit stays: the
    // player makes the runtime, and what it keeps of the modules, only when a rack has one)
    assert!(
        player > 4 * pool && player < 4 * pool + 4_800_000,
        "{player}"
    );
}
