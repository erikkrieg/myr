#[cfg(feature = "layout-config")]
mod configured;
#[cfg(feature = "kitty")]
mod graphics;
mod tables;
mod text;

use myr::perf::Benchmark;
use serde_json::{Value, json};
use std::{
    env::{self, consts},
    process::ExitCode,
};

const USAGE: &str = "just bench [--list] [--quick] [--json] [name-substring]";

fn main() -> ExitCode {
    // Cargo also invokes custom harnesses for `test --all-targets`.
    if !env::args().any(|a| a == "--bench") {
        return ExitCode::SUCCESS;
    }
    let mut suite = Suite::default();
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "--bench" => {}
            "--quick" => suite.quick = true,
            "--json" => suite.json = true,
            "--list" => suite.list = true,
            "--help" | "-h" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            name if !name.starts_with('-') && suite.filter.is_empty() => suite.filter = arg,
            _ => {
                eprintln!("Unexpected argument {arg:?}\n{USAGE}");
                return ExitCode::FAILURE;
            }
        }
    }
    #[cfg(feature = "layout-config")]
    configured::run(&mut suite);
    tables::run(&mut suite);
    text::run(&mut suite);
    #[cfg(feature = "kitty")]
    graphics::run(&mut suite);
    if suite.results.is_empty() {
        eprintln!("No benchmark matched {:?}", suite.filter);
        return ExitCode::FAILURE;
    }
    if suite.json && suite.list {
        println!("{}", Value::Array(suite.results));
    } else if suite.json {
        let report = json!({
            "schema": "myr.bench.v1",
            "os": consts::OS,
            "arch": consts::ARCH,
            "debug_assertions": cfg!(debug_assertions),
            "layout_config": cfg!(feature = "layout-config"),
            "kitty": cfg!(feature = "kitty"),
            "kitty_zlib": cfg!(feature = "kitty-zlib"),
            "quick": suite.quick,
            "benchmarks": suite.results,
        });
        println!("{report}");
    }
    ExitCode::SUCCESS
}

#[derive(Default)]
struct Suite {
    filter: String,
    quick: bool,
    json: bool,
    list: bool,
    results: Vec<Value>,
}

impl Suite {
    fn bench<F, T>(&mut self, name: &str, setup: impl FnOnce() -> F)
    where
        F: FnMut() -> T,
    {
        self.measure(name, setup, |_| None);
    }

    fn measure<F, T>(
        &mut self,
        name: &str,
        setup: impl FnOnce() -> F,
        bytes: impl FnOnce(T) -> Option<usize>,
    ) where
        F: FnMut() -> T,
    {
        if !name.contains(&self.filter) {
            return;
        }
        if self.list {
            if !self.json {
                println!("{name}");
            }
            self.results.push(json!(name));
            return;
        }
        let mut work = setup();
        let graphics_bytes = bytes(work());
        let result = if self.quick {
            Benchmark::quick(work)
        } else {
            Benchmark::run(work)
        };
        let batch = result.operations_per_sample;
        let stats = result.summary;
        if !self.json {
            if self.results.is_empty() {
                println!(
                    "{:<39} {:>12} {:>12} {:>9} {:>11}",
                    "Operation", "Median", "p95", "Batch", "Kitty bytes"
                );
            }
            println!(
                "{name:<39} {:>12} {:>12} {batch:>9} {:>11}",
                format!("{:.2?}", stats.median),
                format!("{:.2?}", stats.p95),
                graphics_bytes.map(|n| n.to_string()).unwrap_or_default()
            );
        }
        self.results.push(json!({
            "name": name,
            "operations_per_sample": batch,
            "median_ns": stats.median.as_nanos(),
            "p95_ns": stats.p95.as_nanos(),
            "samples_ns": result.samples.iter().map(|d| d.as_nanos()).collect::<Vec<_>>(),
            "graphics_bytes": graphics_bytes,
        }));
    }
}
