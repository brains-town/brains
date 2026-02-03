//! Metrics and telemetry helpers.

use ::metrics::{counter, gauge, histogram};
use metrics_exporter_prometheus::PrometheusBuilder;
use std::net::SocketAddr;
use std::time::Duration;

/// Initialize the Prometheus metrics exporter.
///
/// # Errors
/// Returns an error if the metrics exporter cannot be started.
pub fn init_metrics(port: u16) -> anyhow::Result<()> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    PrometheusBuilder::new()
        .with_http_listener(addr)
        .install()
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    Ok(())
}

pub fn record_search(duration: Duration, result_count: usize) {
    histogram!("brains_search_duration_seconds").record(duration.as_secs_f64());
    counter!("brains_search_total").increment(1);
    histogram!("brains_search_result_count").record(result_count as f64);
}

pub fn record_note_created() {
    counter!("brains_notes_created_total").increment(1);
}

pub fn record_cache_stats(entries: u64, cue_note_entries: u64) {
    gauge!("brains_cache_cue_entries").set(entries as f64);
    gauge!("brains_cache_cue_note_entries").set(cue_note_entries as f64);
}

pub fn record_evidence_validation(valid: bool, evidence_type: &str) {
    counter!(
        "brains_evidence_validations_total",
        "type" => evidence_type.to_string(),
        "valid" => valid.to_string()
    )
    .increment(1);
}

pub fn record_graph_traversal(depth: usize, nodes_visited: usize, duration: Duration) {
    histogram!("brains_graph_traversal_duration_seconds").record(duration.as_secs_f64());
    histogram!("brains_graph_traversal_depth").record(depth as f64);
    histogram!("brains_graph_traversal_nodes").record(nodes_visited as f64);
}
