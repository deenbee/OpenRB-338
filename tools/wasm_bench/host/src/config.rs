// The settings of docs/third_party_modules.md 1.4, for the host and for `slow`.
use wasmtime::Config;

pub fn config() -> Config {
    let mut c = Config::new();
    c.consume_fuel(true)
        .signals_based_traps(false)
        .memory_reservation(16 << 20)
        .memory_reservation_for_growth(0)
        .memory_guard_size(0)
        .memory_may_move(false)
        .memory_init_cow(false)
        .max_wasm_stack(64 << 10)
        .wasm_backtrace_max_frames(None)
        .cranelift_nan_canonicalization(false)
        .wasm_simd(true)
        .wasm_relaxed_simd(false);
    c
}
