use wastrumentation_rs_stdlib::*;
use std::{cell::RefCell, collections::{HashMap, HashSet}};

thread_local! {
    static SEEN_LOCATIONS: RefCell<HashMap<u32, HashSet<u32>>> = RefCell::default();
    static PATHS_TAKEN: RefCell<HashMap<(u32, u32), HashSet<u32>>> = RefCell::default();
    static HAS_TABLE: RefCell<HashSet<u32>> = RefCell::default();
}

fn record_path(location: Location, continuation: i32) {
    PATHS_TAKEN.with(|paths| {
        paths.borrow_mut()
            .entry((location.function_index() as u32, location.instruction_index() as u32))
            .or_default()
            .insert(continuation as u32);
    });
}

fn record(location: Location) {
    SEEN_LOCATIONS.with(|seen| {
        seen.borrow_mut()
            .entry(location.function_index() as u32)
            .or_default()
            .insert(location.instruction_index() as u32);
    });
}

#[no_mangle]
pub extern "C" fn instruction_count(f: u32) -> u32 {
    SEEN_LOCATIONS.with(|seen| {
        seen.borrow()
            .get(&f)
            .map(|s| s.len() as u32)
            .unwrap_or(0)
    })
}

#[no_mangle]
pub extern "C" fn instruction_executed(f: u32, i: u32) -> u32 {
    SEEN_LOCATIONS.with(|seen| {
        seen.borrow()
            .get(&f)
            .map(|s| if s.contains(&i) { 1 } else { 0 })
            .unwrap_or(0)
    })
}

#[no_mangle]
pub extern "C" fn paths_taken(f: u32, i: u32) -> u32 {
    PATHS_TAKEN.with(|paths| {
        paths.borrow()
            .get(&(f, i))
            .map(|s| s.len() as u32)
            .unwrap_or(0)
    })
}

#[no_mangle]
pub extern "C" fn path_seen(f: u32, i: u32, outcome: u32) -> u32 {
    PATHS_TAKEN.with(|p| {
        p.borrow().get(&(f, i)).is_some_and(|s| s.contains(&outcome)) as u32
    })
}

#[no_mangle]
pub extern "C" fn reset_coverage() {
    SEEN_LOCATIONS.with(|seen| {
        seen.borrow_mut()
            .clear();
    });
    PATHS_TAKEN.with(|paths| {
        paths.borrow_mut()
            .clear();
    });
}

/*fn check_disable_instrumentation(f: u32) -> bool {
    if HAS_TABLE.with(|s| s.borrow().contains(&f)) {
        return false;
    }
    PATHS_TAKEN.with(|p| {
        p.borrow()
            .iter()
            .filter(|((func, _), _)| *func == f)
            .all(|(_, outcomes)| outcomes.len() == 2)
    })
}*/

advice! { apply (function : WasmFunction, args : MutDynArgs, ress : MutDynResults) {
        let _ = args;
        let _ = ress;
        function.apply();
        /*if check_disable_instrumentation(function.instr_f_idx as u32) {
            function.set_instrumentation(false);
        }*/
    }
}

advice! { if_then_else (
        path_continuation: PathContinuation,
        if_then_else_input_c: IfThenElseInputCount,
        if_then_else_arity: IfThenElseArity,
        location: Location,
    ) {
        let _ = if_then_else_input_c;
        let _ = if_then_else_arity;
        let _ = location;
        record(location);
        record_path(location, path_continuation.value());
        path_continuation
    }
}

advice! { if_then_else_post (
        location: Location,
    ) {
        let _ = location;
        record(location);
    }
}

advice! { if_then (
        path_continuation: PathContinuation,
        if_then_input_c: IfThenInputCount,
        if_then_arity: IfThenArity,
        location: Location,
    ) {
        let _ = if_then_input_c;
        let _ = if_then_arity;
        let _ = location;
        record(location);
        record_path(location, path_continuation.value());
        path_continuation
    }
}

advice! { if_then_post (
        location: Location,
    ) {
        let _ = location;
        record(location);
    }
}

advice! { br (
        branch_target_label: BranchTargetLabel,
        location: Location,
    ) {
        let _ = branch_target_label;
        let _ = location;
        record(location);
    }
}

advice! { br_if (
        path_continuation : ParameterBrIfCondition,
        target_label : ParameterBrIfLabel,
        location: Location,
    ) {
        let _ = target_label;
        let _ = location;
        record(location);
        record_path(location, path_continuation.value());
        path_continuation
    }
}

advice! { br_table (
        branch_table_target: BranchTableTarget,
        branch_table_effective: BranchTableEffective,
        branch_table_default: BranchTableDefault,
        location: Location,
    ) {
        let _ = branch_table_effective;
        let _ = branch_table_default;
        let _ = location;
        record(location);
        // record_path(location, branch_table_target.target());
        HAS_TABLE.with(|s| { s.borrow_mut().insert(location.function_index() as u32); });
        branch_table_target
    }
}

advice! { select (
        path_continuation: PathContinuation,
        location: Location,
    ) {
        let _ = location;
        record(location);
        path_continuation
    }
}

advice! { call pre (
        target_func : FunctionIndex,
        location: Location,
    ) {
        let _ = target_func;
        let _ = location;
        record(location);
    }
}

advice! { call post (
        target_func: FunctionIndex,
        location: Location,
    ) {
        let _ = target_func;
        let _ = location;
        record(location);
    }
}

advice! { call_indirect pre (
        target_func: FunctionTableIndex,
        func_table_ident: FunctionTable,
        location: Location,
    ) {
        let _ = func_table_ident;
        let _ = location;
        record(location);
        target_func
    }
}

advice! { call_indirect post (
        target_func: FunctionTable,
        location: Location,
    ) {
        let _ = target_func;
        let _ = location;
        record(location);
    }
}

advice! { unary(
        operator: UnaryOperator,
        operand: WasmValue,
        location: Location,
    ) {
        let _ = location;
        record(location);
        operator.apply(operand)
    }
}

advice! { binary(
        operator: BinaryOperator,
        l_operand: WasmValue,
        r_operand: WasmValue,
        location: Location,
    ) {
        let _ = location;
        record(location);
        operator.apply(l_operand, r_operand)
    }
}

advice! { drop (
        location: Location,
    ) {
        let _ = location;
        record(location);
    }
}

advice! { return_ (
        location: Location,
    ) {
        let _ = location;
        record(location);
    }
}

advice! { const_(
        value: WasmValue,
        location: Location,
    ) {
        let _ = location;
        record(location);
        value
    }
}

advice! { local(
        value: WasmValue,
        index: LocalIndex,
        local_op: LocalOp,
        location: Location,
    ) {
        let _ = index;
        let _ = local_op;
        let _ = location;
        record(location);
        value
    }
}

advice! { global(
        value: WasmValue,
        index: GlobalIndex,
        global_op: GlobalOp,
        location: Location,
    ) {
        let _ = index;
        let _ = global_op;
        let _ = location;
        record(location);
        value
    }
}

advice! { load(
        store_index: LoadIndex,
        offset: LoadOffset,
        operation: LoadOperation,
        location: Location,
    ) {
        let _ = location;
        record(location);
        operation.perform(&store_index, &offset)
    }
}

advice! { store(
        store_index: StoreIndex,
        value: WasmValue,
        offset: StoreOffset,
        operation: StoreOperation,
        location: Location,
    ) {
        let _ = location;
        record(location);
        operation.perform(&store_index, &value, &offset);
    }
}

advice! { memory_size (
        size: WasmValue,
        index: MemoryIndex,
        location: Location,
    ) {
        let _ = index;
        let _ = location;
        record(location);
        size
    }
}

advice! { memory_grow (
        amount: WasmValue,
        index: MemoryIndex,
        location: Location,
    ) {
        let _ = location;
        record(location);
        index.grow(amount)
    }
}

advice! { memory_init (
        location: Location,
    ) {
        let _ = location;
        record(location);
        // original instruction performed anyway
    }
}

advice! { memory_copy (
        location: Location,
    ) {
        let _ = location;
        record(location);
        // original instruction performed anyway
    }
}

advice! { memory_fill (
        location: Location,
    ) {
        let _ = location;
        record(location);
        // original instruction performed anyway
    }
}

advice! { block pre (
        block_input_count: BlockInputCount,
        block_arity: BlockArity,
        location: Location,
    ) {
        let _ = block_input_count;
        let _ = block_arity;
        let _ = location;
        record(location);
    }
}

advice! { block post (
        location: Location,
    ) {
        let _ = location;
        let _ = location;
        record(location);
    }
}

advice! { loop_ pre (
        loop_input_count: LoopInputCount,
        loop_arity: LoopArity,
        location: Location,
    ) {
        let _ = loop_input_count;
        let _ = loop_arity;
        let _ = location;
        record(location);
    }
}

advice! { loop_ post (
        location: Location,
    ) {
        let _ = location;
        record(location);
    }
}
