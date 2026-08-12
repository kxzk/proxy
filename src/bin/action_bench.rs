use std::error::Error;
use std::hint::black_box;
use std::time::{Duration, Instant};

use proxy::actions::diagnostics::SafePrimitiveBench;

const SAMPLE_COUNT: usize = 50;

fn main() -> Result<(), Box<dyn Error>> {
    let mut bench = SafePrimitiveBench::new()?;
    println!(
        "Running {SAMPLE_COUNT} safe samples per primitive. This switches between Codex and Chrome but posts no input events."
    );

    bench.activate_codex()?;
    print_summary(
        "activate_codex (already frontmost)",
        measure(|| bench.activate_codex()),
    )?;
    print_summary(
        "activate_codex (Chrome frontmost)",
        measure_recorded(|| {
            bench.activate_chrome()?;
            let started_at = Instant::now();
            bench.activate_codex()?;
            Ok(started_at.elapsed())
        }),
    )?;
    print_summary(
        "visible_tasks_by_recency",
        measure(|| bench.read_visible_tasks().map(black_box).map(|_| ())),
    )?;
    print_summary(
        "global_state",
        measure(|| bench.read_global_state().map(black_box).map(|_| ())),
    )?;
    bench.activate_codex()?;
    Ok(())
}

fn measure(mut operation: impl FnMut() -> std::io::Result<()>) -> std::io::Result<Vec<Duration>> {
    let mut samples = Vec::with_capacity(SAMPLE_COUNT);
    for _ in 0..SAMPLE_COUNT {
        let started_at = Instant::now();
        operation()?;
        samples.push(started_at.elapsed());
    }
    Ok(samples)
}

fn measure_recorded(
    mut operation: impl FnMut() -> std::io::Result<Duration>,
) -> std::io::Result<Vec<Duration>> {
    let mut samples = Vec::with_capacity(SAMPLE_COUNT);
    for _ in 0..SAMPLE_COUNT {
        samples.push(operation()?);
    }
    Ok(samples)
}

fn print_summary(label: &str, samples: std::io::Result<Vec<Duration>>) -> std::io::Result<()> {
    let mut samples = samples?;
    samples.sort_unstable();
    println!(
        "{label}: median={:.3} ms p95={:.3} ms max={:.3} ms",
        milliseconds(samples[SAMPLE_COUNT / 2]),
        milliseconds(samples[(SAMPLE_COUNT * 95).div_ceil(100) - 1]),
        milliseconds(samples[SAMPLE_COUNT - 1])
    );
    Ok(())
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}
