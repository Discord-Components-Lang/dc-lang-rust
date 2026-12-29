//! Measure one whole template render and a batch of 1,000 sequential renders.
//! Use separate engines for cache hits and forced misses. File watching is off.
use dcl::{Engine, Result, Value};
use serde_json::json;
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

struct Case {
    path: &'static str,
    args: Value,
}

impl Case {
    async fn run(&self, engine: &Engine) -> Result<()> {
        black_box(engine.render(self.path, &self.args).await?);
        Ok(())
    }
}

async fn time_batch(engine: &Engine, cases: &[Case], batch: usize) -> Result<Duration> {
    let before = engine.cache_stats();
    let start = Instant::now();
    for case in cases.iter().cycle().take(batch) {
        case.run(engine).await?;
    }
    let elapsed = start.elapsed();
    let after = engine.cache_stats();
    assert_eq!(after.hits - before.hits, batch as u64);
    assert_eq!(after.misses, before.misses);
    Ok(elapsed)
}

/// Sum render times only. Dropping the previous AST is benchmark setup.
async fn time_misses(engine: &Engine, cases: &[Case]) -> Result<Duration> {
    let before = engine.cache_stats();
    let mut elapsed = Duration::ZERO;
    for case in cases.iter().cycle().take(BATCH) {
        engine.clear_cache();
        let start = Instant::now();
        case.run(engine).await?;
        elapsed += start.elapsed();
    }
    let after = engine.cache_stats();
    assert_eq!(after.misses - before.misses, BATCH as u64);
    assert_eq!(after.hits, before.hits);
    Ok(elapsed)
}

const BATCH: usize = 1000;

#[derive(Default, Clone, Copy)]
struct Sample {
    single: Duration,
    cached: Duration,
    uncached: Duration,
}

impl Sample {
    async fn measure(warm: &Engine, cold: &Engine, cases: &[Case]) -> Result<Self> {
        Ok(Self {
            single: time_batch(warm, cases, 1).await?,
            cached: time_batch(warm, cases, BATCH).await?,
            uncached: time_misses(cold, cases).await?,
        })
    }
}

fn median<const N: usize>(mut samples: [Duration; N]) -> Duration {
    samples.sort_unstable();
    samples[N / 2]
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let cases = [
        Case {
            path: "profile/NotFound",
            args: json!([]),
        },
        Case {
            path: "profile/Feedback",
            args: json!([]),
        },
        Case {
            path: "profile/PlayerProfile",
            args: json!({
                "player": {"name": "Alice", "level": 25, "is_premium": true, "roles": ["Admin", "Moderator"]}
            }),
        },
        Case {
            path: "expedition/Expedition",
            args: json!({
                "leader": "Alice",
                "quests": [
                    {"title":"Find the compass","complete":true,"rewards":[
                        {"name":"Gold","amount":100},{"name":"XP","amount":75}
                    ]},
                    {"title":"Reach the summit","complete":false,"rewards":[]},
                    {"title":"Light the beacon","complete":true,"rewards":[
                        {"name":"Gems","amount":5},{"name":"XP","amount":250}
                    ]}
                ]
            }),
        },
    ];
    let engine = dcl::builder()
        .directory("components")
        .watch(false)
        .build()
        .await?;
    let cold = dcl::builder()
        .directory("components")
        .watch(false)
        .build()
        .await?;
    for case in &cases {
        for _ in 0..100 {
            case.run(&engine).await?;
        }
    }

    // Keep the single render and the batch close in time. Rotate the first
    // case to distribute warm-up and frequency changes across all templates.
    const SAMPLES: usize = 31;
    let mut measurements = vec![[Sample::default(); SAMPLES]; cases.len()];
    let mut mixed = [Sample::default(); SAMPLES];
    for (round, sample) in mixed.iter_mut().enumerate() {
        for offset in 0..cases.len() {
            let i = (round + offset) % cases.len();
            measurements[i][round] =
                Sample::measure(&engine, &cold, std::slice::from_ref(&cases[i])).await?;
        }
        *sample = Sample::measure(&engine, &cold, &cases).await?;
    }
    println!(
        "{:<28} {:>15} {:>18} {:>20}",
        "Template", "1 cached (µs)", "1000 cached (ms)", "1000 uncached (ms)"
    );
    for (case, samples) in cases.iter().zip(measurements) {
        let single = median(samples.map(|s| s.single));
        let cached = median(samples.map(|s| s.cached));
        let uncached = median(samples.map(|s| s.uncached));
        println!(
            "{:<28} {:>15.2} {:>18.2} {:>20.2}",
            case.path,
            single.as_secs_f64() * 1e6,
            cached.as_secs_f64() * 1e3,
            uncached.as_secs_f64() * 1e3
        );
    }
    println!(
        "{:<28} {:>15} {:>18.2} {:>20.2}",
        "Mixed (250 each)",
        "-",
        median(mixed.map(|s| s.cached)).as_secs_f64() * 1e3,
        median(mixed.map(|s| s.uncached)).as_secs_f64() * 1e3
    );
    Ok(())
}
