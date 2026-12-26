//! The guest in wasmtime with the settings of docs/third_party_modules.md 1.4.
//! `host GUEST.wasm` times it; `host GUEST.wasm --check` only loads, runs and checks it.
mod config;

use common::*;
use config::config;
use wasmtime::*;

/// The budget of `orb_process(32)` (2.3).
const BUDGET: u64 = 650_000;

struct Guest {
    store: Store<()>,
    instance: Instance,
    memory: Memory,
    input: usize,
    output: usize,
}

type Call = TypedFunc<u32, i32>;

impl Guest {
    fn new(engine: &Engine, module: &Module) -> Result<Guest> {
        let mut store = Store::new(engine, ());
        store.set_fuel(u64::MAX / 2)?;
        let instance = Instance::new(&mut store, module, &[])?;
        instance
            .get_typed_func::<f64, ()>(&mut store, "init")?
            .call(&mut store, 44100.0)?;
        let mut pointer = |name| -> Result<usize> {
            let f = instance.get_typed_func::<(), u32>(&mut store, name)?;
            Ok(f.call(&mut store, ())? as usize)
        };
        let (input, output) = (pointer("in_ptr")?, pointer("out_ptr")?);
        let memory = instance
            .get_memory(&mut store, "memory")
            .expect("no memory");
        Ok(Guest {
            store,
            instance,
            memory,
            input,
            output,
        })
    }

    fn func(&mut self, name: &str) -> Call {
        self.instance
            .get_typed_func(&mut self.store, name)
            .expect(name)
    }

    /// One block: the input in, the call, the output out.
    fn block(&mut self, f: &Call, i: &Buf, o: &mut Buf) {
        let data = self.memory.data_mut(&mut self.store);
        let (words, _) = data[self.input..][..MAX * 16].as_chunks_mut::<8>();
        for (d, x) in words.iter_mut().zip(i.iter().flatten()) {
            *d = x.to_le_bytes();
        }
        f.call(&mut self.store, MAX as u32)
            .expect("trap while processing");
        let data = self.memory.data(&self.store);
        let (words, _) = data[self.output..][..MAX * 16].as_chunks::<8>();
        for (s, x) in words.iter().zip(o.iter_mut().flatten()) {
            *x = f64::from_le_bytes(*s);
        }
    }
}

/// A call that must end in `want`, on a new thread as the audio thread is.
fn trap(engine: &Engine, module: &Module, name: &'static str, fuel: u64, want: Trap) -> bool {
    let mut guest = Guest::new(engine, module).expect("instance");
    let f = guest.func(name);
    guest.store.set_fuel(fuel).unwrap();
    std::thread::spawn(move || {
        let mut got = None;
        let mut events = 0;
        let time = ms(|| {
            let (r, n) = armed(|| f.call(&mut guest.store, 0));
            got = r.err().and_then(|e| e.downcast_ref::<Trap>().copied());
            events = n;
        });
        let ok = got == Some(want);
        let us = time * 1e3;
        println!("C|{name}|{ok}|{got:?} after {us:.1} us, {events} allocator events");
        ok
    })
    .join()
    .unwrap()
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let wasm = std::fs::read(&args[1])?;
    let check = args.iter().any(|a| a == "--check");
    let engine = Engine::new(&config())?;
    let module = Module::new(&engine, &wasm)?;
    let words = wasm.iter().map(|&b| u64::from(b));
    println!("F|guest|{} bytes, FNV-1a {:016x}", wasm.len(), fnv(words));
    for name in ["eq", "delay"] {
        let mut guest = Guest::new(&engine, &module)?;
        let f = guest.func(name);
        println!("H|{name}|{:016x}", hash(|i, o| guest.block(&f, i, o)));
    }
    let mut ok = trap(
        &engine,
        &module,
        "unreach",
        BUDGET,
        Trap::UnreachableCodeReached,
    );
    ok &= trap(&engine, &module, "oob", BUDGET, Trap::MemoryOutOfBounds);
    ok &= trap(&engine, &module, "spin", BUDGET, Trap::OutOfFuel);
    if !check {
        let mut compile: Vec<f64> = (0..11)
            .map(|_| ms(|| drop(Module::new(&engine, &wasm).unwrap())))
            .collect();
        let mut instance: Vec<f64> = (0..21)
            .map(|_| ms(|| drop(Guest::new(&engine, &module).unwrap())))
            .collect();
        println!("T|compile|{:.3}", median(&mut compile));
        println!("T|instance|{:.3}", median(&mut instance));
        for name in ["eq", "delay", "nop"] {
            let mut guest = Guest::new(&engine, &module)?;
            let f = guest.func(name);
            let allocs = run(&format!("wasm {name}"), GROUP, |i, o| guest.block(&f, i, o));
            ok &= allocs == 0;
        }
    }
    assert!(
        ok,
        "a check failed: a trap, the fuel or an allocation while processing"
    );
    Ok(())
}
