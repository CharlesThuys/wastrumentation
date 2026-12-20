mod utils;
use utils::*;

use chrono::Utc;
use std::{fs, io, time::Instant};

const RUNS: u32 = 2;
const RESULT_DIR: &str = "results/";
const BENCH_NAME: &str = "bertha-test-pre-toggle-coverage-test-wasmr3-";

fn main() -> io::Result<()> {
    let programs = load_programs()?;
    let analyses = load_analyses()?;
    println!("Loaded programs: {:?}", programs);
    println!("Loaded analyses: {:?}", analyses);
    let platforms = ["wasmtime", "wasmer"]; //, "wizeng"];

    let time = Utc::now();
    fs::create_dir(RESULT_DIR.to_owned() + BENCH_NAME + &time.to_rfc3339())?;

    let mut size_wtr = csv::Writer::from_path(
        RESULT_DIR.to_owned() + BENCH_NAME + &time.to_rfc3339() + "/sizes.csv",
    )?;
    let mut run_wtr = csv::Writer::from_path(
        RESULT_DIR.to_owned() + BENCH_NAME + &time.to_rfc3339() + "/result.csv",
    )?;

    let start_time = Instant::now();

    for program_path in programs {
        // The complete WASM program as raw bytes.
        let program: Vec<u8> = fs::read(&program_path)?;
        let program_name = program_path.file_stem().unwrap().to_str().unwrap();
        /*
        // Uninstrumented program_size
        println!("Benchmarking {} ({} bytes)", program_name, program.len());
        size_wtr.serialize(SizeResult {
            bytes: program.len() as u32,
            program_name: program_name.to_string(),
            instrumentation: "uninstrumented".to_string(),
            analysis_name: "".to_string(),
            path_height: 0,
            error: "".to_string(),
        })?;
        size_wtr.flush()?;

        for platform in platforms {
            println!("Benchmarking {program_name} on {platform} (uninstrumented)");
            if let Err(err) = run_bench(
                platform,
                program_name,
                &program,
                "",
                "uninstrumented",
                RUNS,
                0,
                &mut run_wtr,
            ) {
                run_wtr.serialize(BenchmarkResult {
                    duration_ms: 0,
                    duration_ns: 0,
                    program_name: program_name.to_string(),
                    instrumentation: "enabled".to_string(),
                    analysis_name: "".to_string(),
                    run: 0,
                    path_height: 0,
                    error: err.to_string(),
                    platform: platform.to_string(),
                })?;
                run_wtr.flush()?;
            }
        }*/
        
        for analysis_path in &analyses {
            let analysis_name = analysis_path.file_stem().unwrap().to_str().unwrap();

            let disabled = instrument(&program, analysis_name, true).unwrap();

            let enabled =
                match instrument(&program, analysis_name, false) {
                    Ok(instrumented) => {
                        size_wtr.serialize(SizeResult {
                            bytes: instrumented.len() as u32,
                            program_name: program_name.to_string(),
                            instrumentation: "toggle-extension".to_string(),
                            analysis_name: analysis_name.to_string(),
                            path_height: 0,
                            error: "".to_string(),
                        })?;
                        size_wtr.flush()?;
                        instrumented
                    }
                    Err(err) => {
                        size_wtr.serialize(SizeResult {
                            bytes: 0,
                            program_name: program_name.to_string(),
                            instrumentation: "toggle-extension".to_string(),
                            analysis_name: analysis_name.to_string(),
                            path_height: 0,
                            error: err.to_string(),
                        })?;
                        size_wtr.flush()?;
                        continue;
                    }
                };
            
            for platform in platforms {
                for (instrumentation, bench_program) in [
                    ("enabled", &enabled),
                    ("disabled", &disabled),
                ] {
                    println!("Benchmarking {program_name} on {platform} ({instrumentation})");
                    if let Err(err) = run_bench(
                        platform,
                        program_name,
                        bench_program,
                        analysis_name,
                        instrumentation,
                        RUNS,
                        0,
                        &mut run_wtr,
                    ) {
                        run_wtr.serialize(BenchmarkResult {
                            duration_ms: 0,
                            duration_ns: 0,
                            program_name: program_name.to_string(),
                            instrumentation: instrumentation.to_string(),
                            analysis_name: analysis_name.to_string(),
                            run: 0,
                            path_height: 0,
                            error: err.to_string(),
                            platform: platform.to_string(),
                        })?;
                        run_wtr.flush()?;
                    }
                }
            }
        }
    }
    println!("Total bencmark time: {:?}", start_time.elapsed());
    Ok(())
}
