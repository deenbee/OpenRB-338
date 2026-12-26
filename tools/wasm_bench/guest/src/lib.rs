//! The module under test: dsp as `wasm32-unknown-unknown`. Empty on other targets.
#![cfg(target_arch = "wasm32")]
// `&*&raw const IN` is a reference to a `static mut` without naming it as one.
#![allow(clippy::deref_addrof)]
use dsp::*;

static mut IN: [[f64; MAX]; 2] = [[0.0; MAX]; 2];
static mut OUT: [[f64; MAX]; 2] = [[0.0; MAX]; 2];
static mut EQ: Option<Eq> = None;
static mut DL: Option<Delay> = None;

#[unsafe(no_mangle)]
pub extern "C" fn init(sr: f64) {
    unsafe {
        EQ = Some(Eq::new(sr));
        DL = Some(Delay::new(sr));
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn in_ptr() -> u32 {
    &raw const IN as u32
}
#[unsafe(no_mangle)]
pub extern "C" fn out_ptr() -> u32 {
    &raw const OUT as u32
}
#[unsafe(no_mangle)]
pub extern "C" fn eq(n: u32) -> i32 {
    let eq = unsafe { (*&raw mut EQ).as_mut() }.unwrap();
    unsafe { eq.process(&*&raw const IN, &mut *&raw mut OUT, n as usize) };
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn delay(n: u32) -> i32 {
    let delay = unsafe { (*&raw mut DL).as_mut() }.unwrap();
    unsafe { delay.process(&*&raw const IN, &mut *&raw mut OUT, n as usize) };
    0
}
/// The cost of a call that does nothing.
#[unsafe(no_mangle)]
pub extern "C" fn nop(_n: u32) -> i32 {
    0
}
/// A load out of bounds.
#[unsafe(no_mangle)]
pub extern "C" fn oob(_n: u32) -> i32 {
    unsafe { core::ptr::read_volatile(core::hint::black_box(0xFFFF_0000u32) as *const i32) }
}
#[unsafe(no_mangle)]
pub extern "C" fn unreach(_n: u32) -> i32 {
    core::arch::wasm32::unreachable()
}
/// A loop without an end.
#[unsafe(no_mangle)]
pub extern "C" fn spin(_n: u32) -> i32 {
    let mut x = 0u32;
    loop {
        x = core::hint::black_box(x.wrapping_add(1));
    }
}
