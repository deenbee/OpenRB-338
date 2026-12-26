//! Does fuel bound the time? The endless loops and the bulk memory calls of
//! docs/third_party_modules.md 2.3, with the settings of 1.4.
// the host's own settings
#[path = "../../host/src/config.rs"]
mod config;

use common::{median, ms};
use config::config;
use wasmtime::*;

const BUDGET: u64 = 650_000;

const WAT: &str = r#"(module
 (memory (export "memory") 256 256)
 (func (export "fill") (param i32) (memory.fill (i32.const 0) (i32.const 1) (local.get 0)))
 (func (export "copy") (param i32) (memory.copy (i32.const 1) (i32.const 0) (local.get 0)))
 (func (export "additions") (param i32)
   (loop (local.set 0 (i32.add (local.get 0) (i32.const 1))) (br 0)))
 (func (export "fills of 1 byte") (param i32)
   (loop (memory.fill (i32.const 0) (i32.const 1) (i32.const 1)) (br 0)))
 (func (export "square roots") (param i32) (local f64) (local.set 1 (f64.const 2))
   (loop (local.set 1 (f64.sqrt (f64.sqrt (f64.sqrt (f64.sqrt
     (f64.sqrt (f64.sqrt (f64.sqrt (f64.sqrt (local.get 1))))))))))
     (br 0)))
 (func (export "refused memory.grow") (param i32)
   (loop (drop (memory.grow (i32.const 1))) (br 0)))
 ;; a permutation of 2^18 cache lines with one cycle
 (func (export "chase_init") (local i32 i32)
   (loop
     (local.set 1 (i32.and (i32.add (i32.mul (local.get 0) (i32.const 1664525))
       (i32.const 1013904223)) (i32.const 262143)))
     (i32.store (i32.shl (local.get 0) (i32.const 6)) (i32.shl (local.get 1) (i32.const 6)))
     (local.set 0 (i32.add (local.get 0) (i32.const 1)))
     (br_if 0 (i32.lt_u (local.get 0) (i32.const 262144)))))
 (func (export "loads that miss the cache") (param i32)
   (loop (local.set 0 (i32.load (i32.load (i32.load (i32.load
     (i32.load (i32.load (i32.load (i32.load (local.get 0))))))))))
     (br 0))))"#;

/// Lets the memory be made, then refuses to let it grow.
struct Refuse(bool);

impl ResourceLimiter for Refuse {
    fn memory_growing(&mut self, _: usize, _: usize, _: Option<usize>) -> Result<bool> {
        Ok(!self.0)
    }
    fn table_growing(&mut self, _: usize, _: usize, _: Option<usize>) -> Result<bool> {
        Ok(!self.0)
    }
}

fn main() -> Result<()> {
    let engine = Engine::new(&config())?;
    let module = Module::new(&engine, wat::parse_str(WAT)?)?;
    let instance = || -> Result<(Store<Refuse>, Instance)> {
        let mut store = Store::new(&engine, Refuse(false));
        store.limiter(|l| l);
        store.set_fuel(1 << 40)?;
        let instance = Instance::new(&mut store, &module, &[])?;
        Ok((store, instance))
    };
    let out_of_fuel = |r: Result<()>| {
        let trap = r.expect_err("no trap").downcast_ref::<Trap>().copied();
        assert_eq!(trap, Some(Trap::OutOfFuel));
    };

    // B|call|fuel|median, min and max in us with the memory already touched
    // S|call|us until the trap with the budget|whether nothing was written
    for (name, bytes) in [("fill", 16 << 20), ("copy", (16 << 20) - 1)] {
        let (mut store, i) = instance()?;
        let f = i.get_typed_func::<i32, ()>(&mut store, name)?;
        f.call(&mut store, bytes)?;
        let mut v = vec![];
        for _ in 0..21 {
            store.set_fuel(1 << 40)?;
            v.push(ms(|| f.call(&mut store, bytes).unwrap()) * 1e3);
        }
        let fuel = (1u64 << 40) - store.get_fuel()?;
        let mid = median(&mut v);
        println!("B|{name}|{fuel}|{mid:.1}|{:.1}|{:.1}", v[0], v[v.len() - 1]);
        let memory = i.get_memory(&mut store, "memory").expect("no memory");
        memory.data_mut(&mut store)[..2].copy_from_slice(&[9, 0]);
        store.set_fuel(BUDGET)?;
        let mut r = Ok(());
        let us = ms(|| r = f.call(&mut store, bytes)) * 1e3;
        out_of_fuel(r);
        println!("S|{name}|{us:.1}|{}", memory.data(&store)[..2] == [9, 0]);
    }

    // L|loop|median of the medians of 3 runs of 101 calls|min|max, us until the trap
    let loops = [
        "additions",
        "fills of 1 byte",
        "square roots",
        "refused memory.grow",
        "loads that miss the cache",
    ];
    for name in loops {
        let (mut medians, mut all) = (vec![], vec![]);
        for _ in 0..3 {
            let (mut store, i) = instance()?;
            i.get_typed_func::<(), ()>(&mut store, "chase_init")?
                .call(&mut store, ())?;
            store.data_mut().0 = true;
            let f = i.get_typed_func::<i32, ()>(&mut store, name)?;
            let mut v = vec![];
            for n in 0..101 {
                store.set_fuel(BUDGET)?;
                // the loads start at another line in each call
                let at = (n * 2593 % 262_144) * 64;
                let mut r = Ok(());
                v.push(ms(|| r = f.call(&mut store, at)) * 1e3);
                out_of_fuel(r);
            }
            medians.push(median(&mut v));
            all.extend(v);
        }
        median(&mut all);
        let (min, max) = (all[0], all[all.len() - 1]);
        println!("L|{name}|{:.1}|{min:.1}|{max:.1}", median(&mut medians));
    }
    Ok(())
}
