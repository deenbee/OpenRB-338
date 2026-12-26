//! dsp without WebAssembly: the base for the size and the time.
use common::*;
use dsp::{Delay, Eq};
use std::hint::black_box;

fn main() {
    let (mut e, mut d) = (Eq::new(44100.0), Delay::new(44100.0));
    println!("H|eq|{:016x}", hash(|i, o| e.process(i, o, MAX)));
    println!("H|delay|{:016x}", hash(|i, o| d.process(i, o, MAX)));
    let (mut e, mut d) = (Box::new(Eq::new(44100.0)), Box::new(Delay::new(44100.0)));
    let mut allocs = run("native eq", GROUP, |i, o| e.process(black_box(i), o, MAX));
    allocs += run("native delay", GROUP, |i, o| {
        d.process(black_box(i), o, MAX)
    });
    assert_eq!(allocs, 0, "allocations while processing");
}
