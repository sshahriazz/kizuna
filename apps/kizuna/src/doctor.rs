//! `kizuna doctor`: check every dependency once and explain what is wrong.

use kizuna_health::{Monitor, Outcome};

/// Runs all probes once, prints a table, returns `true` if the node could start.
pub async fn run(monitor: &Monitor) -> bool {
    let results = monitor.run_once().await;
    println!("kizuna doctor · {}\n", kizuna_build_info::LONG_VERSION);
    let mut required_failing = 0;
    let mut optional_failing = 0;
    for r in &results {
        let (mark, detail) = match &r.outcome {
            Outcome::Ok(d) => ("✓", d.as_str()),
            Outcome::Failing(d) if r.required => {
                required_failing += 1;
                ("✗", d.as_str())
            }
            Outcome::Failing(d) => {
                optional_failing += 1;
                ("!", d.as_str())
            }
            Outcome::Pending => ("…", "not checked"),
        };
        let kind = if r.required { "required" } else { "optional" };
        let ms = r
            .latency
            .map_or_else(String::new, |d| format!("{} ms", d.as_millis()));
        println!("  {mark} {:<12} {kind:<9} {ms:>7}  {detail}", r.name);
    }
    println!();
    match (required_failing, optional_failing) {
        (0, 0) => println!("ready: every dependency is healthy"),
        (0, n) => println!("degraded: {n} optional dependency(ies) failing; the server can start"),
        (n, _) => println!(
            "NOT ready: {n} required dependency(ies) failing; `kizuna serve` would report 503"
        ),
    }
    required_failing == 0
}
