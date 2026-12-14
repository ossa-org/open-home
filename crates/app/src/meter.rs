use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt::Write;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use open_home_protocol::{FailureCode, PluginId};
use serde::Serialize;

use crate::hub::Span;

const SPANS: usize = 1000;
const BUCKETS: [f64; 8] = [0.001, 0.005, 0.02, 0.1, 0.5, 2.0, 10.0, 60.0];

/// What was counted for one plugin since the portal started.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginNumbers {
    pub acts: u64,
    pub failures: BTreeMap<&'static str, u64>,
    pub seconds: f64,
    #[serde(skip)]
    buckets: [u64; BUCKETS.len()],
    pub changes: u64,
    pub events: u64,
    pub requests: u64,
    pub starts: u64,
    pub processor: f64,
    pub memory: u64,
    pub own: BTreeMap<String, f64>,
}

#[derive(Debug, Default)]
struct Kept {
    plugins: HashMap<PluginId, PluginNumbers>,
    spans: VecDeque<Span>,
}

/// Counts what passes the bus. Plugins do nothing for it.
#[derive(Debug, Default)]
pub struct Meter(Mutex<Kept>);

impl Meter {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn count(&self, plugin: &PluginId, count: impl FnOnce(&mut PluginNumbers)) {
        let mut kept = self.kept();
        match kept.plugins.get_mut(plugin) {
            Some(numbers) => count(numbers),
            None => count(kept.plugins.entry(plugin.clone()).or_default()),
        }
    }

    pub(crate) fn acted(&self, span: Span, took: Duration, failure: Option<FailureCode>) {
        let seconds = took.as_secs_f64();
        self.count(&span.plugin, |numbers| {
            numbers.acts += 1;
            numbers.seconds += seconds;
            for (bucket, limit) in numbers.buckets.iter_mut().zip(BUCKETS) {
                *bucket += u64::from(seconds <= limit);
            }
            if let Some(code) = failure {
                *numbers.failures.entry(code.name()).or_default() += 1;
            }
        });
        let mut kept = self.kept();
        if kept.spans.len() == SPANS {
            kept.spans.pop_front();
        }
        kept.spans.push_back(span);
    }

    pub fn numbers(&self, plugin: &PluginId) -> PluginNumbers {
        self.kept().plugins.get(plugin).cloned().unwrap_or_default()
    }

    /// The last things that were done, the newest first.
    pub fn spans(&self, plugin: Option<&PluginId>) -> Vec<Span> {
        self.kept()
            .spans
            .iter()
            .rev()
            .filter(|span| plugin.is_none_or(|plugin| span.plugin == *plugin))
            .cloned()
            .collect()
    }

    pub(crate) fn forget(&self, plugin: &PluginId) {
        self.kept().plugins.remove(plugin);
    }

    /// Everything in the text format of Prometheus.
    pub fn prometheus(&self) -> String {
        let plugins: BTreeMap<_, _> = self.kept().plugins.clone().into_iter().collect();
        let mut text = String::new();
        let mut family =
            |name: &str, kind: &str, lines: &dyn Fn(&str, &PluginNumbers) -> String| {
                let _ = writeln!(text, "# TYPE open_home_{name} {kind}");
                for (plugin, numbers) in &plugins {
                    text.push_str(&lines(plugin.as_str(), numbers));
                }
            };
        let simple = |name: &'static str, value: fn(&PluginNumbers) -> f64| {
            move |plugin: &str, numbers: &PluginNumbers| {
                format!(
                    "open_home_{name}{{plugin=\"{plugin}\"}} {}\n",
                    value(numbers)
                )
            }
        };
        family("act_seconds", "histogram", &|plugin, numbers| {
            let mut lines = String::new();
            for (limit, count) in BUCKETS.iter().zip(numbers.buckets) {
                let _ = writeln!(
                    lines,
                    "open_home_act_seconds_bucket{{plugin=\"{plugin}\",le=\"{limit}\"}} {count}"
                );
            }
            let _ = write!(
                lines,
                "open_home_act_seconds_bucket{{plugin=\"{plugin}\",le=\"+Inf\"}} {acts}\n\
                 open_home_act_seconds_sum{{plugin=\"{plugin}\"}} {}\n\
                 open_home_act_seconds_count{{plugin=\"{plugin}\"}} {acts}\n",
                numbers.seconds,
                acts = numbers.acts,
            );
            lines
        });
        family("act_failures_total", "counter", &|plugin, numbers| {
            let lines = numbers.failures.iter().map(|(code, count)| {
                format!(
                    "open_home_act_failures_total{{plugin=\"{plugin}\",code=\"{code}\"}} {count}\n"
                )
            });
            lines.collect()
        });
        #[allow(clippy::cast_precision_loss)]
        {
            family(
                "changes_total",
                "counter",
                &simple("changes_total", |one| one.changes as f64),
            );
            family(
                "events_total",
                "counter",
                &simple("events_total", |one| one.events as f64),
            );
            family(
                "requests_total",
                "counter",
                &simple("requests_total", |one| one.requests as f64),
            );
            family(
                "starts_total",
                "counter",
                &simple("starts_total", |one| one.starts as f64),
            );
            family(
                "memory_bytes",
                "gauge",
                &simple("memory_bytes", |one| one.memory as f64),
            );
        }
        family(
            "processor_ratio",
            "gauge",
            &simple("processor_ratio", |one| one.processor),
        );
        family("plugin_metric", "gauge", &|plugin, numbers| {
            let lines = numbers.own.iter().map(|(name, value)| {
                format!("open_home_plugin_metric{{plugin=\"{plugin}\",name=\"{name}\"}} {value}\n")
            });
            lines.collect()
        });
        text
    }
}
