// Rust STD
use std::path::absolute;

use indoc::formatdoc;
// Wastrumentation imports
use rust_to_wasm_compiler::{Profile, WasiSupport};
use wastrumentation::{compiler::Compiles, Configuration, PrimaryTarget, Wastrumenter};
use wastrumentation_lang_assemblyscript::compile::compiler::Compiler as ASCompiler;
use wastrumentation_lang_rust::compile::options::{ManifestSource, RustSource, RustSourceCode};
use wastrumentation_lang_rust::compile::{compiler::Compiler, options::RustSource::Manifest};
use wastrumentation_lang_rust::generate::analysis::Hook;
use wastrumentation_lang_rust::generate::analysis::RustAnalysisSpec;

// Wasmtime imports
use wasmtime::{Config, Engine, Instance, Linker, Module, Store};
use wasmtime_wasi::p1::{self as preview1, WasiP1Ctx};
use wasmtime_wasi::WasiCtxBuilder;

// Bring macros in scope
mod wasmtime_macros;

mod integration_util;
use integration_util::*;

const TAINT_INPUT_SOURCE: &str = r#"
static mut GLOBAL_COUNT_TWO: i32 = 0;

#[no_mangle]
pub extern "C" fn g(input: i32) -> i32 {
    unsafe { GLOBAL_COUNT_TWO += 2 };
    let a = input + 1;
    let b = a * 10;
    let c = b - 25;
    #[allow(arithmetic_overflow)]
    return c >> 1;
}

#[no_mangle]
pub extern "C" fn f(input: i32) -> i32 {
    if input == 0 {
        return 12345;
    };
    let x = 2 * input;
    let y = 5 + x;
    let z = g(y) * g(y);
    return z;
}
"#;

#[test]
fn test_analysis_denan() {
    const INPUT_PROGRAM_SOURCE: &str = r#"
    fn g(a: f32, b: f32, c: f64, d: f64, e: f32) -> (f32, f64) {
        (a + b + e, d + c)
    }

    #[no_mangle] pub extern "C" fn identity_f32(n: f32) -> f32 { n }
    #[no_mangle] pub extern "C" fn identity_f64(n: f64) -> f64 { n }
    #[no_mangle] pub extern "C" fn f() -> f32 {
        let (f32, f64) = g(
                  f32::NAN, // f32
            200.0000000000, // f32
                  f64::NAN, // f64
                  f64::NAN, // f64
            -10.0000000000, // f32
        );
        f32 + (f64 as f32)
    }
    "#;
    const SOURCE: Source = Source::Rust(
        INPUT_PROGRAM_SOURCE,
        WasiSupport::Disabled,
        Profile::Release,
    );

    /////////////
    // COMPILE //
    /////////////
    let input_program = SOURCE.to_input_program();

    let mut store = Store::<()>::default();
    let module = Module::from_binary(store.engine(), &input_program).unwrap();
    let instance = Instance::new(&mut store, &module, &[]).unwrap();

    declare_fns_from_wasm! {instance, store,
        f            [   ] [f32],
        identity_f32 [f32] [f32],
        identity_f64 [f64] [f64],
    };

    assert!(wasm_call! {store, f}.is_nan());
    assert_eq!(wasm_call! {store, identity_f32, 0.0}, 0.0);
    assert_eq!(wasm_call! {store, identity_f32, 9.9}, 9.9);
    assert!(wasm_call! {store, identity_f32, f32::NAN}.is_nan());
    assert_eq!(wasm_call! {store, identity_f64, 0.0}, 0.0);
    assert_eq!(wasm_call! {store, identity_f64, 9.9}, 9.9);
    assert!(wasm_call! {store, identity_f64, f64::NAN}.is_nan());

    // CHECK uninstrumentd

    ////////////////
    // INSTRUMENT //
    ////////////////
    let analysis_compiler = Compiler::setup_compiler().expect("Setup Rust compiler");
    let instrumentation_compiler =
        ASCompiler::setup_compiler().expect("Setup AssemblyScript compiler");

    const PATH_INPUT_ANLYSIS: &str = "./tests/analyses/rust/denan/Cargo.toml";
    let source = Manifest(WasiSupport::Enabled, absolute(PATH_INPUT_ANLYSIS).unwrap());
    let hooks = vec![
        Hook::GenericApply,
        Hook::Unary,
        Hook::Binary,
        Hook::Const,
        Hook::Local,
        Hook::Global,
        Hook::Load,
        Hook::Store,
    ]
    .into_iter()
    .collect();
    let analysis = RustAnalysisSpec { source, hooks }.into();

    let configuration = Configuration {
        target_indices: None,
        primary_selection: Some(PrimaryTarget::Analysis),
        start_disabled: false,
        path_height: None,
    };

    let wastrumenter = Wastrumenter::new(instrumentation_compiler.into(), analysis_compiler.into());
    let wastrumented = wastrumenter
        .wastrument(&input_program, analysis, &configuration)
        .expect("Wastrumentation should succeed");

    /////////////////////
    // WASMTIME ENGINE //
    /////////////////////

    let stdout = wasmtime_wasi::p2::pipe::MemoryOutputPipe::new(usize::MAX);
    let stderr = wasmtime_wasi::p2::pipe::MemoryOutputPipe::new(usize::MAX);

    // Construct the wasm engine
    let mut config = Config::new();
    config
        .wasm_backtrace(true)
        .wasm_backtrace_details(wasmtime::WasmBacktraceDetails::Enable);
    let engine = Engine::new(&config).unwrap();

    // Add the WASI preview1 API to the linker (will be implemented in terms of the preview2 API)
    let mut linker: Linker<WasiP1Ctx> = Linker::new(&engine);
    preview1::add_to_linker_sync(&mut linker, |t| t).unwrap();

    // Add capabilities (e.g. filesystem access) to the WASI preview2 context here.
    // Here only stdio is inherited, but see docs of `WasiCtxBuilder` for more.
    let wasi_ctx = WasiCtxBuilder::new()
        .stdout(stdout.clone())
        .stderr(stderr.clone())
        .build_p1();

    let mut store = Store::new(&engine, wasi_ctx);

    // Note: This is a module built against the preview1 WASI API.
    let module = Module::from_binary(&engine, &wastrumented).unwrap();

    linker.module(&mut store, "main", &module).unwrap();

    declare_fns_from_linker! { linker, store, "main",
        f            [   ] [f32],
        identity_f32 [f32] [f32],
        identity_f64 [f64] [f64],
    };

    // Invoke & assert `denan` did its job!
    assert_eq!(wasm_call! {store, f}, 0.0);
    assert_eq!(wasm_call! {store, identity_f32, 0.0}, 0.0);
    assert_eq!(wasm_call! {store, identity_f32, 9.9}, 9.9);
    assert_eq!(wasm_call! {store, identity_f32, f32::NAN}, 0.0);
    assert_eq!(wasm_call! {store, identity_f64, 0.0}, 0.0);
    assert_eq!(wasm_call! {store, identity_f64, 9.9}, 9.9);
    assert_eq!(wasm_call! {store, identity_f64, f64::NAN}, 0.0);
}

#[test]
fn test_analysis_forward_guiicons() {
    //////////////////////////
    // COMPILE & INSTRUMENT //
    //////////////////////////

    let analysis_compiler = Compiler::setup_compiler().expect("Setup Rust compiler");
    let instrumentation_compiler =
        ASCompiler::setup_compiler().expect("Setup AssemblyScript compiler");

    const PATH_INPUT_ANLYSIS: &str = "./tests/analyses/rust/memory-tracing/Cargo.toml";
    let source = Manifest(WasiSupport::Disabled, absolute(PATH_INPUT_ANLYSIS).unwrap());
    let hooks = vec![Hook::Load, Hook::Store].into_iter().collect();
    let analysis = RustAnalysisSpec { source, hooks }.into();

    let configuration = Configuration {
        target_indices: None,
        primary_selection: Some(PrimaryTarget::Target),
        start_disabled: false,
        path_height: None,
    };

    // Read input program
    let input_program = include_bytes!("guiicons.wasm").to_vec();

    // Perform instrumentation
    let wastrumenter = Wastrumenter::new(instrumentation_compiler.into(), analysis_compiler.into());
    let wastrumented = wastrumenter
        .wastrument(&input_program, analysis, &configuration)
        .expect("Wastrumentation should succeed");

    /////////////////////
    // WASMTIME ENGINE //
    /////////////////////
    let engine = Engine::default();
    let mut store = Store::<()>::new(&engine, ());
    let module = Module::from_binary(&engine, &wastrumented).unwrap();
    let instance = Instance::new(&mut store, &module, &[]).unwrap();

    // Fetch & Invoke
    declare_fns_from_wasm!(instance, store, _start [] []);
    declare_fns_from_wasm!(instance, store, total_accesses [] [i64]);

    wasm_call!(store, _start);
    assert_eq!(wasm_call!(store, total_accesses), 78790915);
}

#[test]
fn test_analysis_safe_heap() {
    const SOURCE: Source =
        Source::Rust(TAINT_INPUT_SOURCE, WasiSupport::Disabled, Profile::Release);

    // TODO: Currently this test is missing a misaligned memory read!
    //////////////////////////
    // COMPILE & INSTRUMENT //
    //////////////////////////

    let analysis_compiler = Compiler::setup_compiler().expect("Setup Rust compiler");
    let instrumentation_compiler =
        ASCompiler::setup_compiler().expect("Setup AssemblyScript compiler");

    const PATH_INPUT_ANLYSIS: &str = "./tests/analyses/rust/safe-heap/Cargo.toml";
    let source = Manifest(WasiSupport::Enabled, absolute(PATH_INPUT_ANLYSIS).unwrap());
    let hooks = vec![Hook::Load, Hook::Store].into_iter().collect();
    let analysis = RustAnalysisSpec { source, hooks }.into();

    let configuration = Configuration {
        target_indices: None,
        primary_selection: Some(PrimaryTarget::Analysis),
        start_disabled: false,
        path_height: None,
    };

    let input_program = SOURCE.to_input_program();
    let wastrumenter = Wastrumenter::new(instrumentation_compiler.into(), analysis_compiler.into());
    let wastrumented = wastrumenter
        .wastrument(&input_program, analysis, &configuration)
        .expect("Wastrumentation should succeed");

    /////////////////////
    // WASMTIME ENGINE //
    /////////////////////

    let stdout = wasmtime_wasi::p2::pipe::MemoryOutputPipe::new(usize::MAX);
    let stderr = wasmtime_wasi::p2::pipe::MemoryOutputPipe::new(usize::MAX);

    // Construct the wasm engine
    let mut config = Config::new();
    config
        .wasm_backtrace(true)
        .wasm_backtrace_details(wasmtime::WasmBacktraceDetails::Enable);
    let engine = Engine::new(&config).unwrap();

    // Add the WASI preview1 API to the linker (will be implemented in terms of the preview2 API)
    let mut linker: Linker<WasiP1Ctx> = Linker::new(&engine);
    preview1::add_to_linker_sync(&mut linker, |t| t).unwrap();

    // Add capabilities (e.g. filesystem access) to the WASI preview2 context here.
    // Here only stdio is inherited, but see docs of `WasiCtxBuilder` for more.
    let wasi_ctx = WasiCtxBuilder::new()
        .stdout(stdout.clone())
        .stderr(stderr.clone())
        .build_p1();

    let mut store = Store::new(&engine, wasi_ctx);

    // Note: This is a module built against the preview1 WASI API.
    let module = Module::from_binary(&engine, &wastrumented).unwrap();

    linker.module(&mut store, "main", &module).unwrap();

    // Fetch & Invoke
    declare_fns_from_linker! { linker, store, "main", f [i32] [i32]};
    assert_eq!(wasm_call! {store, f, 10}, 13689);
}

#[test]
fn test_analysis_memory_introspection() {
    const INPUT_PROGRAM_SOURCE: &str = r#"
    #[no_mangle] pub extern "C" fn reserve_bytes(n: i64) {
        let memory = vec![0u8; n.try_into().unwrap()];
        std::mem::forget(memory);
    }
    "#;

    const ANALYSIS_SOURCE_CODE: &str = r#"
    use wastrumentation_rs_stdlib::*;
    static mut LAST_MEM_READ: i32 = 0;
    #[no_mangle] pub extern "C" fn report_last_mem_size() -> i32 {
        unsafe { LAST_MEM_READ } }
    advice! { apply (func: WasmFunction, _args: MutDynArgs, _ress: MutDynResults) {
            func.apply();
            unsafe { LAST_MEM_READ = base_memory_size(0) }; } }
    "#;

    const SOURCE: Source = Source::Rust(
        INPUT_PROGRAM_SOURCE,
        WasiSupport::Disabled,
        rust_to_wasm_compiler::Profile::Dev,
    );
    /////////////
    // COMPILE //
    /////////////
    let input_program = SOURCE.to_input_program();

    let mut store = Store::<()>::default();
    let module = Module::from_binary(store.engine(), &input_program).unwrap();
    let instance = Instance::new(&mut store, &module, &[]).unwrap();

    declare_fns_from_wasm! { instance, store, reserve_bytes [i64] [] };
    wasm_call! {store, reserve_bytes, 1};
    wasm_call! {store, reserve_bytes, 5_000_000};

    ////////////////
    // INSTRUMENT //
    ////////////////
    let analysis_compiler = Compiler::setup_compiler().expect("Setup Rust compiler");
    let instrumentation_compiler =
        ASCompiler::setup_compiler().expect("Setup AssemblyScript compiler");

    let manifest_source = {
        let wastrumentation_rs_stdlib =
            absolute("./tests/analyses/rust/wastrumentation-rs-stdlib").unwrap();
        let wastrumentation_rs_stdlib = wastrumentation_rs_stdlib.to_string_lossy();

        formatdoc! { r#"
            package.name = "rust-wasp-call-stack"
            package.version = "0.1.0"
            package.edition = "2021"
            lib.crate-type = ["cdylib"]
            dependencies.wee_alloc = "0.4.5"
            dependencies.wastrumentation-rs-stdlib = {{ path = "{wastrumentation_rs_stdlib}", features = ["std"] }}
            profile.release.strip = true
            profile.release.lto = true
            profile.release.panic = "abort"
            [workspace]"#
        }
    };

    let source = RustSource::SourceCode(
        WasiSupport::Enabled,
        ManifestSource(manifest_source),
        RustSourceCode(ANALYSIS_SOURCE_CODE.into()),
    );
    let hooks = vec![Hook::GenericApply].into_iter().collect();
    let analysis = RustAnalysisSpec { source, hooks }.into();

    let configuration = Configuration {
        target_indices: None,
        // NOTE: here, the primary target [IS] important since
        // the reported `base_memory_size(0)` in the analysis
        // must target the input program!
        primary_selection: Some(PrimaryTarget::Target),
        start_disabled: false,
        path_height: None,
    };

    let wastrumenter = Wastrumenter::new(instrumentation_compiler.into(), analysis_compiler.into());
    let wastrumented = wastrumenter
        .wastrument(&input_program, analysis, &configuration)
        .expect("Wastrumentation should succeed");

    /////////////////////
    // WASMTIME ENGINE //
    /////////////////////

    let stdout = wasmtime_wasi::p2::pipe::MemoryOutputPipe::new(usize::MAX);
    let stderr = wasmtime_wasi::p2::pipe::MemoryOutputPipe::new(usize::MAX);

    // Construct the wasm engine
    let mut config = Config::new();
    config
        .wasm_backtrace(true)
        .wasm_backtrace_details(wasmtime::WasmBacktraceDetails::Enable);
    let engine = Engine::new(&config).unwrap();

    // Add the WASI preview1 API to the linker (will be implemented in terms of the preview2 API)
    let mut linker: Linker<WasiP1Ctx> = Linker::new(&engine);
    preview1::add_to_linker_sync(&mut linker, |t| t).unwrap();

    // Add capabilities (e.g. filesystem access) to the WASI preview2 context here.
    // Here only stdio is inherited, but see docs of `WasiCtxBuilder` for more.
    let wasi_ctx = WasiCtxBuilder::new()
        .stdout(stdout.clone())
        .stderr(stderr.clone())
        .build_p1();

    let mut store = Store::new(&engine, wasi_ctx);

    // Note: This is a module built against the preview1 WASI API.
    let module = Module::from_binary(&engine, &wastrumented).unwrap();
    linker.module(&mut store, "main", &module).unwrap();

    declare_fns_from_linker! { linker, store, "main",
        reserve_bytes        [i64] [   ],
        report_last_mem_size [   ] [i32],
    };

    // Before first call, memory is 'empty'
    assert_eq!(wasm_call! {store, report_last_mem_size}, 0);
    wasm_call! {store, reserve_bytes, 1};
    // after first call, needed memory is reserved [__...__]
    assert_eq!(wasm_call! {store, report_last_mem_size}, 18);
    wasm_call! {store, reserve_bytes, 10};
    // subsequent call does not grow beyond rsrvd  [__...__]
    assert_eq!(wasm_call! {store, report_last_mem_size}, 18);
    (0..5000).for_each(|_| wasm_call! {store, reserve_bytes, 10});
    // sufficient subsequent calls do grow beyond: [__...__+]
    assert_eq!(wasm_call! {store, report_last_mem_size}, 19);
    (0..5000).for_each(|_| wasm_call! {store, reserve_bytes, 10});
    // sufficient subsequent calls do grow beyond: [__...__++]
    assert_eq!(wasm_call! {store, report_last_mem_size}, 20);
    wasm_call! {store, reserve_bytes, 500_000};
    // many more subsequent calls do grow beyond:  [__...__++++++++++]
    assert_eq!(wasm_call! {store, report_last_mem_size}, 28);
}

#[test]
fn test_analysis_forward_pacalc() {
    //////////////////////////
    // COMPILE & INSTRUMENT //
    //////////////////////////

    let analysis_compiler = Compiler::setup_compiler().expect("Setup Rust compiler");
    let instrumentation_compiler =
        ASCompiler::setup_compiler().expect("Setup AssemblyScript compiler");

    const PATH_INPUT_ANLYSIS: &str = "./tests/analyses/rust/forward/Cargo.toml";
    let source = Manifest(WasiSupport::Disabled, absolute(PATH_INPUT_ANLYSIS).unwrap());
    let hooks = Hook::all_hooks();
    let analysis = RustAnalysisSpec { source, hooks }.into();

    let configuration = Configuration {
        target_indices: None,
        primary_selection: Some(PrimaryTarget::Target),
        start_disabled: false,
        path_height: None,
    };

    // Read input program
    let input_program = include_bytes!("pacalc.wasm").to_vec();

    // Perform instrumentation
    let wastrumenter = Wastrumenter::new(instrumentation_compiler.into(), analysis_compiler.into());
    let wastrumented = wastrumenter
        .wastrument(&input_program, analysis, &configuration)
        .expect("Wastrumentation should succeed");

    /////////////////////
    // WASMTIME ENGINE //
    /////////////////////
    let engine = Engine::default();
    let mut store = Store::<()>::new(&engine, ());
    let module = Module::from_binary(&engine, &wastrumented).unwrap();
    let instance = Instance::new(&mut store, &module, &[]).unwrap();

    // Fetch & Invoke
    declare_fns_from_wasm!(instance, store, _start [] []);
    wasm_call!(store, _start);
}

#[test]
fn test_coverage() {

     const SOURCE: Source =
        Source::Rust(TAINT_INPUT_SOURCE, WasiSupport::Disabled, Profile::Release);

    // TODO: Currently this test is missing a misaligned memory read!
    //////////////////////////
    // COMPILE & INSTRUMENT //
    //////////////////////////

    let analysis_compiler = Compiler::setup_compiler().expect("Setup Rust compiler");
    let instrumentation_compiler =
        ASCompiler::setup_compiler().expect("Setup AssemblyScript compiler");

    const PATH_INPUT_ANLYSIS: &str = "./tests/analyses/rust/coverage/Cargo.toml";
    let source = Manifest(WasiSupport::Disabled, absolute(PATH_INPUT_ANLYSIS).unwrap());
    let hooks = Hook::all_hooks();
    let analysis = RustAnalysisSpec { source, hooks }.into();

    let configuration = Configuration {
        target_indices: None,
        primary_selection: Some(PrimaryTarget::Analysis),
        start_disabled: false,
    };

    let input_program = SOURCE.to_input_program();
    let wastrumenter = Wastrumenter::new(instrumentation_compiler.into(), analysis_compiler.into());
    let wastrumented = wastrumenter
        .wastrument(&input_program, analysis, &configuration)
        .expect("Wastrumentation should succeed");

    let engine = Engine::default();
    let mut store = Store::<()>::new(&engine, ());
    let module = Module::from_binary(&engine, &wastrumented).unwrap();
    let instance = Instance::new(&mut store, &module, &[]).unwrap();

    // Fetch & Invoke
    declare_fns_from_wasm!(instance, store, 
        f [i32] [i32],
        g [i32] [i32],
        instruction_count [i32] [i32],
        instruction_executed [i32, i32] [i32],
        reset_coverage [] [],
        paths_taken [i32, i32] [i32],
        get_instrumentation [i32] [i32],
    );

    println!("Instrumentation status for functions");
    for i in 0..5 {
        let n = wasm_call!(store, get_instrumentation, i);
        println!("function {i}: {n}");
    }

    println!("Initial instruction counts:");
    for k in 0..10 {
        let n = wasm_call!(store, instruction_count, k);
        if n > 0 { println!("function {k}: {n}"); }
    }
    wasm_call!(store, f, 0);
    println!("After calling f(0)");
    for k in 0..10 {
        let n = wasm_call!(store, instruction_count, k);
        if n > 0 { println!("function {k}: {n}"); }
    };
    println!("Instrumentation status for functions");
    for i in 0..5 {
        let n = wasm_call!(store, get_instrumentation, i);
        println!("function {i}: {n}");
    }

    // wasm_call!(store, g, 3);
    println!("After calling g(3)");
    for k in 0..10 {
        let n = wasm_call!(store, instruction_count, k);
        if n > 0 { println!("function {k}: {n}"); }
    }
    println!("Instrumentation status for functions");
    for i in 0..5 {
        let n = wasm_call!(store, get_instrumentation, i);
        println!("function {i}: {n}");
    }

    wasm_call!(store, f, 5);
    println!("After calling f(5)");
    for k in 0..10 {
        let n = wasm_call!(store, instruction_count, k);
        if n > 0 { println!("function {k}: {n}"); }
    }
    println!("Instrumentation status for functions");
    for i in 0..5 {
        let n = wasm_call!(store, get_instrumentation, i);
        println!("function {i}: {n}");
    }

    println!("Before resetting coverage");
    
    for k in 0..10 {
        let n = wasm_call!(store, instruction_count, k);
        if n > 0 { println!("function {k}: {n}"); }
    }
    
    wasm_call!(store, reset_coverage);
    println!("After resetting coverage");
    for k in 0..10 {
        let n = wasm_call!(store, instruction_count, k);
        if n > 0 { println!("function {k}: {n}"); }
    }

    println!("Paths taken for function 0");
    for i in 0..22 {
        let n = wasm_call!(store, paths_taken, 0, i);
        if n > 0 { println!("function 0, instruction {i}: {n}"); }
    }

    wasm_call!(store, f, 0);
    /*for i in 0..22 {
        let n = wasm_call!(store, instruction_executed, 0, i);
        println!("function 0, instruction {i}: {n}");
    }*/
    println!("Paths taken for function 0: arg 0");
    for i in 0..22 {
        let n = wasm_call!(store, paths_taken, 0, i);
        if n > 0 { println!("function 0, instruction {i}: {n}"); }
    }


    wasm_call!(store, f, 5);
    /*for i in 0..22 {
        let n = wasm_call!(store, instruction_executed, 0, i);
        println!("function 0, instruction {i}: {n}");
    }*/
    println!("Paths taken for function 0: arg 5");
    for i in 0..22 {
        let n = wasm_call!(store, paths_taken, 0, i);
        if n > 0 { println!("function 0, instruction {i}: {n}"); }
    }    
}
