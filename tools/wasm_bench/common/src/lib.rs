//! What the programs share: the counting allocator, the timing loop and the hash.
//! They print lines of `tag|field|...`, which run.sh reads.
pub use dsp::MAX;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

struct Counting;
static EVENTS: AtomicU64 = AtomicU64::new(0);
thread_local!(static ARMED: Cell<bool> = const { Cell::new(false) });

fn note() {
    if ARMED.try_with(Cell::get).unwrap_or(false) {
        EVENTS.fetch_add(1, Ordering::Relaxed);
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        note();
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        note();
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The result of `f`, and the allocations and frees it made on this thread.
pub fn armed<R>(f: impl FnOnce() -> R) -> (R, u64) {
    let before = EVENTS.load(Ordering::Relaxed);
    ARMED.with(|a| a.set(true));
    let r = f();
    ARMED.with(|a| a.set(false));
    (r, EVENTS.load(Ordering::Relaxed) - before)
}

pub type Buf = [[f64; MAX]; 2];

/// Blocks timed together: one where the time stamp counter is (x86), else 16 for `Instant`.
pub const GROUP: usize = if cfg!(target_arch = "x86_64") { 1 } else { 16 };

#[cfg(target_arch = "x86_64")]
fn ticks(_: Instant) -> u64 {
    use core::arch::x86_64::{_mm_lfence, _rdtsc};
    unsafe {
        _mm_lfence();
        let t = _rdtsc();
        _mm_lfence();
        t
    }
}
#[cfg(not(target_arch = "x86_64"))]
fn ticks(origin: Instant) -> u64 {
    origin.elapsed().as_nanos() as u64
}

/// Milliseconds `f` takes.
pub fn ms(f: impl FnOnce()) -> f64 {
    let start = Instant::now();
    f();
    start.elapsed().as_secs_f64() * 1e3
}

/// Sorts `v` and returns its middle value.
pub fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Xorshift noise at 0.25.
pub fn noise() -> Vec<Buf> {
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut block = || {
        let mut b = [[0.0; MAX]; 2];
        for x in b.iter_mut().flatten() {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            *x = (s as i64 as f64 / i64::MAX as f64) * 0.25;
        }
        b
    };
    (0..256).map(|_| block()).collect()
}

/// One run of `f(input, output)`: 1 s of warm-up, then up to 400,000 blocks or 4 s, timed in
/// groups of `group` blocks under the allocation counter. Prints and returns the allocations.
pub fn run(name: &str, group: usize, mut f: impl FnMut(&Buf, &mut Buf)) -> u64 {
    let signal = noise();
    let mut out = [[0.0; MAX]; 2];
    let origin = Instant::now();
    let start = ticks(origin);
    let mut i = 0usize;
    while origin.elapsed().as_millis() < 1000 {
        f(&signal[i & 255], &mut out);
        i += 1;
    }
    let per_us = (ticks(origin) - start) as f64 / origin.elapsed().as_secs_f64() / 1e6;
    let mut t: Vec<u64> = Vec::with_capacity(400_000 / group);
    let (_, allocs) = armed(|| {
        let s = Instant::now();
        while t.len() < 400_000 / group && (t.len() & 255 != 0 || s.elapsed().as_secs() < 4) {
            let a = ticks(origin);
            for _ in 0..group {
                f(&signal[i & 255], &mut out);
                i += 1;
            }
            t.push(ticks(origin) - a);
        }
    });
    std::hint::black_box(&out);
    t.sort_unstable();
    let q = |p: f64| t[((t.len() - 1) as f64 * p) as usize] as f64 / per_us / group as f64;
    let blocks = t.len() * group;
    println!(
        "R|{name}|{:.3}|{:.3}|{allocs}|{blocks}|{group}",
        q(0.5),
        q(0.99)
    );
    allocs
}

/// FNV-1a over 64-bit words.
pub fn fnv(words: impl IntoIterator<Item = u64>) -> u64 {
    words.into_iter().fold(0xcbf2_9ce4_8422_2325, |h, w| {
        (h ^ w).wrapping_mul(0x100_0000_01b3)
    })
}

/// The hash of the bits of 2000 blocks of output.
pub fn hash(mut f: impl FnMut(&Buf, &mut Buf)) -> u64 {
    let mut out = [[0.0; MAX]; 2];
    let mut bits = Vec::with_capacity(2000 * 2 * MAX);
    for b in noise().iter().cycle().take(2000) {
        f(b, &mut out);
        bits.extend(out.iter().flatten().map(|x| x.to_bits()));
    }
    fnv(bits)
}
