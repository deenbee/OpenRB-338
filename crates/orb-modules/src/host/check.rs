//! The first check of a `dsp.wasm` (docs/third_party_modules.md 3.4), before anything of it is
//! compiled: it is valid WebAssembly with the allowed features only, it imports nothing, and
//! compiling it is bounded.
//!
//! The size of the file alone does not bound the compiler: a function of a few bytes can declare
//! 50,000 locals, and two bytes can move 1,000 values. So the work is estimated ([`MAX_WORK`]),
//! and the size of a function, on which the compiler's memory depends, is limited.

use wasmtime::wasmparser::{
    BinaryReaderError, FuncToValidate, FuncValidatorAllocations, FunctionBody, Operator, Parser,
    Payload, ValidPayload, Validator, ValidatorResources,
};

use super::settings::{
    FEATURES, MAX_FUNCTION_BYTES, MAX_FUNCTION_WORK, MAX_FUNCTIONS, MAX_LOCALS, MAX_SEGMENTS,
    MAX_TYPES, MAX_WORK,
};
use super::wasm_problem;
use crate::MAX_WASM_BYTES;
use crate::problem::Problem;

/// The work of each function, of each instruction, of a value that a call moves, and of a value
/// that crosses a loop's start or a block around the loop, against 1 for another operand or a
/// value that crosses a branch. From measurements (tests/host_compile.rs): a unit takes at most
/// 2 us or so, whatever it is of.
const FUNCTION: u64 = 256;
const INSTRUCTION: u64 = 24;
const CALL_VALUE: u64 = 8;
const LOOP_VALUE: u64 = 16;

pub(super) fn check(wasm: &[u8]) -> Result<(), Problem> {
    if wasm.len() as u64 > MAX_WASM_BYTES {
        let found = format!("{} bytes", wasm.len());
        return Err(wasm_problem(
            "$",
            &found,
            &format!("at most {MAX_WASM_BYTES}"),
        ));
    }
    let mut validator = Validator::new_with_features(FEATURES);
    let mut allocations = FuncValidatorAllocations::default();
    let mut work = 0;
    for payload in Parser::new(0).parse_all(wasm) {
        let payload = payload.map_err(invalid)?;
        // Before the validator: what a module imports says more than which type is unknown.
        if let Payload::ImportSection(imports) = &payload
            && let Some(import) = imports.clone().into_imports().next()
        {
            let import = import.map_err(invalid)?;
            let found = format!("{}.{}", import.module, import.name);
            return Err(wasm_problem("import", &found, "a module without imports"));
        }
        let (count, what, most) = match &payload {
            Payload::TypeSection(types) => (types.count(), "types", MAX_TYPES),
            Payload::FunctionSection(functions) => (functions.count(), "functions", MAX_FUNCTIONS),
            Payload::DataSection(data) => (data.count(), "data segments", MAX_SEGMENTS),
            Payload::ElementSection(elements) => {
                (elements.count(), "element segments", MAX_SEGMENTS)
            }
            _ => (0, "", 0),
        };
        if count > most {
            let found = format!("{count} {what}");
            return Err(wasm_problem("$", &found, &format!("at most {most}")));
        }
        if let ValidPayload::Func(function, body) = validator.payload(&payload).map_err(invalid)? {
            allocations = check_function(function, &body, allocations, &mut work)?;
        }
    }
    Ok(())
}

fn invalid(e: BinaryReaderError) -> Problem {
    wasm_problem(
        "$",
        &e.to_string(),
        "a valid WebAssembly module of ABI 1.0's features",
    )
}

/// Validates one function and adds what it costs to `work`.
fn check_function(
    function: FuncToValidate<ValidatorResources>,
    body: &FunctionBody,
    allocations: FuncValidatorAllocations,
    work: &mut u64,
) -> Result<FuncValidatorAllocations, Problem> {
    let index = function.index;
    let too_much =
        |found: String, limit: String| wasm_problem(&format!("function {index}"), &found, &limit);
    let bytes = body.range().len();
    if bytes > MAX_FUNCTION_BYTES {
        let limit = format!("at most {MAX_FUNCTION_BYTES}");
        return Err(too_much(format!("{bytes} bytes"), limit));
    }
    let mut v = function.into_validator(allocations);
    let mut reader = body.get_binary_reader();
    v.read_locals(&mut reader).map_err(invalid)?;
    reader.set_features(FEATURES);
    let locals = v.len_locals();
    if locals > MAX_LOCALS {
        let limit = format!("at most {MAX_LOCALS}");
        return Err(too_much(format!("{locals} locals"), limit));
    }
    let before = *work;
    let (results, _) = Operator::Return.operator_arity(&v).unwrap_or_default();
    *work += FUNCTION + u64::from(locals) + u64::from(results);
    while !reader.eof() {
        let at = reader.original_position();
        let op = reader.peek_operator(&v.visitor(at)).map_err(invalid)?;
        // Of an instruction that is not valid: the validator says so below.
        let (takes, gives) = op.operator_arity(&v).unwrap_or_default();
        let moved = u64::from(takes) + u64::from(gives);
        // What crosses an edge of the flow of control: at worst, every local changed.
        let crosses = u64::from(locals) + moved;
        let depth = u64::from(v.control_stack_height());
        *work += INSTRUCTION
            + match &op {
                Operator::Call { .. } | Operator::CallIndirect { .. } => CALL_VALUE * moved,
                // the compiler also looks at every loop around a loop
                Operator::Loop { .. } => LOOP_VALUE * (crosses + depth),
                Operator::Br { .. } | Operator::BrIf { .. } => crosses,
                // an edge for each place it can go to
                Operator::BrTable { targets } => {
                    let targets = u64::from(targets.len()) + 1;
                    targets + crosses * targets.min(depth)
                }
                Operator::Block { .. } | Operator::If { .. } | Operator::Else => {
                    crosses + u64::from(v.operand_stack_height())
                }
                _ => moved,
            };
        let (most, what) = match *work - before > MAX_FUNCTION_WORK {
            true => (MAX_FUNCTION_WORK, "the function"),
            false => (MAX_WORK, "the module"),
        };
        if *work > MAX_WORK || most == MAX_FUNCTION_WORK {
            return Err(too_much(
                format!("more than {most} units of work to compile {what} this far"),
                "less code (docs/third_party_modules.md 3.1)".to_string(),
            ));
        }
        reader
            .visit_operator(&mut v.visitor(at))
            .and_then(|valid| valid)
            .map_err(invalid)?;
    }
    reader
        .finish_expression(&v.visitor(reader.original_position()))
        .map_err(invalid)?;
    Ok(v.into_allocations())
}
