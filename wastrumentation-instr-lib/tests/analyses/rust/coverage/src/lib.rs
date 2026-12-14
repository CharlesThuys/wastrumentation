use wastrumentation_rs_stdlib::*;

/////
// START ADVICE SPECIFICATION //
//                         /////
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

static BODY_LENGTHS: LazyLock<Mutex<HashMap<i32, HashSet<i32>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static mut BODY_COUNT: i32 = 0;
    
#[no_mangle]
pub extern "C" fn get_body_lengths(f: i32) -> i32 {
    let length = BODY_LENGTHS.lock().unwrap()
    .get(&f)
    .map(|set| set.len() as i32)
    .unwrap_or(0);
    length
}

#[no_mangle]
pub extern "C" fn get_body_count() -> i32 {
    unsafe { BODY_COUNT }
}


advice! { apply (function : WasmFunction, args : MutDynArgs, ress : MutDynResults) {
        let _ = args;
        let _ = ress;
        unsafe {
            BODY_LENGTHS.lock().unwrap()
            .entry(function.instr_f_idx)
            .or_default()
            .insert(function.body_length);
        }
    
        function.apply();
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
        path_continuation
    }
}

advice! { if_then_else_post (
        location: Location,
    ) {
        let _ = location;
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
        path_continuation
    }
}

advice! { if_then_post (
        location: Location,
    ) {
        let _ = location;
    }
}

advice! { br (
        branch_target_label: BranchTargetLabel,
        location: Location,
    ) {
        let _ = branch_target_label;
        let _ = location;
    }
}

advice! { br_if (
        path_continuation : ParameterBrIfCondition,
        target_label : ParameterBrIfLabel,
        location: Location,
    ) {
        let _ = target_label;
        let _ = location;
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
        branch_table_target
    }
}

advice! { select (
        path_continuation: PathContinuation,
        location: Location,
    ) {
        let _ = location;
        path_continuation
    }
}

advice! { call pre (
        target_func : FunctionIndex,
        location: Location,
    ) {
        let _ = target_func;
        let _ = location;
    }
}

advice! { call post (
        target_func: FunctionIndex,
        location: Location,
    ) {
        let _ = target_func;
        let _ = location;
    }
}

advice! { call_indirect pre (
        target_func: FunctionTableIndex,
        func_table_ident: FunctionTable,
        location: Location,
    ) {
        let _ = func_table_ident;
        let _ = location;
        target_func
    }
}

advice! { call_indirect post (
        target_func: FunctionTable,
        location: Location,
    ) {
        let _ = target_func;
        let _ = location;
    }
}

advice! { unary(
        operator: UnaryOperator,
        operand: WasmValue,
        location: Location,
    ) {
        let _ = location;
        BODY_LENGTHS.lock().unwrap()
            .entry(location.function_index() as i32)
            .or_default()
            .insert(location.instruction_index() as i32);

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
        BODY_LENGTHS.lock().unwrap()
            .entry(location.function_index() as i32)
            .or_default()
            .insert(location.instruction_index() as i32);
        operator.apply(l_operand, r_operand)
    }
}

advice! { drop (
        location: Location,
    ) {
        let _ = location;
        BODY_LENGTHS.lock().unwrap()
            .entry(location.function_index() as i32)
            .or_default()
            .insert(location.instruction_index() as i32);
    }
}

advice! { return_ (
        location: Location,
    ) {
        let _ = location;
        BODY_LENGTHS.lock().unwrap()
            .entry(location.function_index() as i32)
            .or_default()
            .insert(location.instruction_index() as i32);
    }
}

advice! { const_(
        value: WasmValue,
        location: Location,
    ) {
        let _ = location;
        BODY_LENGTHS.lock().unwrap()
            .entry(location.function_index() as i32)
            .or_default()
            .insert(location.instruction_index() as i32);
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
        BODY_LENGTHS.lock().unwrap()
            .entry(location.function_index() as i32)
            .or_default()
            .insert(location.instruction_index() as i32);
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
        BODY_LENGTHS.lock().unwrap()
            .entry(location.function_index() as i32)
            .or_default()
            .insert(location.instruction_index() as i32);     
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
        unsafe {
            BODY_LENGTHS.lock().unwrap()
                .entry(location.function_index() as i32)
                .or_default()
                .insert(location.instruction_index() as i32);
        }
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
        BODY_LENGTHS.lock().unwrap()
            .entry(location.function_index() as i32)
            .or_default()
            .insert(location.instruction_index() as i32);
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
        BODY_LENGTHS.lock().unwrap()
            .entry(location.function_index() as i32)
            .or_default()
            .insert(location.instruction_index() as i32);
        size
    }
}

advice! { memory_grow (
        amount: WasmValue,
        index: MemoryIndex,
        location: Location,
    ) {
        let _ = location;
        BODY_LENGTHS.lock().unwrap()
            .entry(location.function_index() as i32)
            .or_default()
            .insert(location.instruction_index() as i32); 
        index.grow(amount)
    }
}

advice! { memory_init (
        location: Location,
    ) {
        let _ = location;
        // original instruction performed anyway
    }
}

advice! { memory_copy (
        location: Location,
    ) {
        let _ = location;
        // original instruction performed anyway
    }
}

advice! { memory_fill (
        location: Location,
    ) {
        let _ = location;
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
    }
}

advice! { block post (
        location: Location,
    ) {
        let _ = location;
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
    }
}

advice! { loop_ post (
        location: Location,
    ) {
        let _ = location;
    }
}
