use super::{Metrics, Timings};
use serde_json::{Value, json};
use std::{fmt, time::Duration};

impl Metrics {
    fn series(&self) -> [(&'static str, &Timings); 7] {
        [
            ("dispatch", &self.dispatch),
            ("tick", &self.tick),
            ("draw", &self.draw),
            ("output", &self.output),
            ("frame", &self.frame),
            ("flush_gap", &self.flush_gap),
            ("input_to_flush", &self.input_to_flush),
        ]
    }

    /// The same versioned report as `MYR_PERF=json`, with integer nanoseconds
    /// and `null` for each series without observations.
    pub fn json(&self) -> Value {
        let ns = |duration: Duration| duration.as_nanos().min(u64::MAX as u128) as u64;
        let mut timings = json!({});
        for (name, values) in self.series() {
            timings[name] = match values.summary() {
                None => Value::Null,
                Some(s) => json!({
                    "samples": s.samples,
                    "mean": ns(s.mean),
                    "median": ns(s.median),
                    "p95": ns(s.p95),
                    "max": ns(s.max),
                }),
            };
        }
        json!({
            "schema": "myr.perf.v1",
            "window": Timings::CAPACITY,
            "events": self.events,
            "event_redraws": self.event_redraws,
            "ticks": self.ticks,
            "tick_redraws": self.tick_redraws,
            "frames": self.frames,
            "graphics_bytes": self.graphics_bytes,
            "presented_inputs": self.presented_inputs,
            "input_frames": self.input_frames,
            "timings_ns": timings,
        })
    }
}

impl fmt::Display for Metrics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "Myr · frames {} · graphics bytes {} · events {} · ticks {}",
            self.frames, self.graphics_bytes, self.events, self.ticks
        )?;
        writeln!(
            f,
            "Presented inputs {} · input frames {} · up to {} samples per row",
            self.presented_inputs,
            self.input_frames,
            Timings::CAPACITY
        )?;
        write!(
            f,
            "{:<16} {:>7} {:>12} {:>12} {:>12} {:>12}",
            "Time", "Samples", "Mean", "Median", "p95", "Max"
        )?;
        for (name, values) in self.series() {
            if let Some(s) = values.summary() {
                let time = |value: Duration| format!("{value:.2?}");
                write!(
                    f,
                    "\n{name:<16} {:>7} {:>12} {:>12} {:>12} {:>12}",
                    s.samples,
                    time(s.mean),
                    time(s.median),
                    time(s.p95),
                    time(s.max)
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perf::Summary;

    #[test]
    fn text_report_labels_counts_and_omits_unsampled_series() {
        let mut metrics = Metrics {
            frames: 1,
            input_frames: 1,
            presented_inputs: 1,
            ..Metrics::default()
        };
        metrics.input_to_flush.record(Duration::from_millis(3));
        let report = metrics.to_string();
        assert!(report.contains("frames 1 · graphics bytes 0"));
        assert!(report.contains("Presented inputs 1 · input frames 1"));
        assert!(report.contains("input_to_flush"));
        assert!(!report.contains("flush_gap"));
    }

    #[test]
    fn summary_uses_nearest_rank_and_keeps_extreme_samples() {
        assert_eq!(Summary::of([]), None);
        let summary = Summary::of((1..=20).rev().map(Duration::from_nanos)).unwrap();
        assert_eq!(summary.samples, 20);
        assert_eq!(summary.median, Duration::from_nanos(10));
        assert_eq!(summary.p95, Duration::from_nanos(19));
        assert_eq!(summary.max, Duration::from_nanos(20));
        assert_eq!(Summary::of([Duration::MAX; 2]).unwrap().mean, Duration::MAX);
    }

    #[test]
    fn rolling_window_preserves_order_and_distinguishes_absent_from_zero() {
        let mut metrics = Metrics::default();
        for _ in 0..Timings::CAPACITY {
            metrics.draw.record(Duration::ZERO);
        }
        metrics.draw.record(Duration::from_nanos(999));
        let report = metrics.json();
        assert_eq!(report["schema"], "myr.perf.v1");
        assert_eq!(report["timings_ns"]["draw"]["median"], 0);
        assert_eq!(report["timings_ns"]["draw"]["max"], 999);
        assert_eq!(report["timings_ns"]["draw"]["samples"], Timings::CAPACITY);
        assert_eq!(report["timings_ns"]["input_to_flush"], Value::Null);
        assert_eq!(
            metrics.draw.samples().last(),
            Some(Duration::from_nanos(999))
        );
        assert_eq!(metrics.tick.measure(|| 17), 17);
        assert_eq!(metrics.tick.samples().len(), 1);
    }
}
