use serde_json::Value;
use std::time::Duration;

pub(super) const WINDOW_SECONDS: u64 = 600;
pub(super) const CPU_LIMIT: f64 = 0.25;
pub(super) const RSS_LIMIT: u64 = 1 << 30;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    ControlPlane,
    OtherProduct,
    Infrastructure,
}

impl Group {
    fn index(self) -> usize {
        self as usize
    }
}

pub(super) struct Target {
    pub uid: String,
    pub container: String,
    pub group: Group,
}

#[derive(Clone, Copy)]
struct Reading {
    cpu_time: i128,
    memory_time: i128,
    cpu: u64,
    rss: u64,
}

struct RssSample {
    times: Vec<i128>,
    value: u64,
}

#[derive(Default)]
struct GroupObservations {
    targets: usize,
    first_cpu: Vec<i128>,
    previous_cpu: Vec<Reading>,
    cpu: Vec<f64>,
    cpu_interval_seconds: Option<[f64; 2]>,
    rss: Vec<RssSample>,
    cpu_duplicates: usize,
    memory_duplicates: usize,
}

impl GroupObservations {
    fn push(&mut self, readings: Vec<Reading>, window_start: i128) -> Result<(), String> {
        let rss = readings.iter().try_fold(0_u64, |sum, reading| {
            sum.checked_add(reading.rss).ok_or("RSS sum overflow")
        })?;
        if !self.rss.is_empty()
            || readings
                .iter()
                .all(|reading| reading.memory_time >= window_start)
        {
            if self.rss.last().is_some_and(|previous| {
                readings
                    .iter()
                    .zip(&previous.times)
                    .any(|(now, before)| now.memory_time == *before)
            }) {
                self.memory_duplicates += 1;
            }
            // Keep partial repeats so no observed peak is discarded; coverage uses actual times.
            self.rss.push(RssSample {
                times: readings.iter().map(|reading| reading.memory_time).collect(),
                value: rss,
            });
        }
        if self.previous_cpu.is_empty() {
            if readings
                .iter()
                .all(|reading| reading.cpu_time >= window_start)
            {
                self.first_cpu = readings.iter().map(|reading| reading.cpu_time).collect();
                self.previous_cpu = readings;
            }
        } else if readings
            .iter()
            .zip(&self.previous_cpu)
            .any(|(now, before)| now.cpu_time == before.cpu_time)
        {
            // Only this group waits for its cached sample; other groups keep their own intervals.
            self.cpu_duplicates += 1;
        } else {
            // A cached member delays this whole group's delta; report that measured span.
            for (now, before) in readings.iter().zip(&self.previous_cpu) {
                let seconds = (now.cpu_time - before.cpu_time) as f64 / 1e9;
                let range = self.cpu_interval_seconds.get_or_insert([seconds; 2]);
                range[0] = range[0].min(seconds);
                range[1] = range[1].max(seconds);
            }
            self.cpu.push(
                readings
                    .iter()
                    .zip(&self.previous_cpu)
                    .map(|(now, before)| {
                        (now.cpu - before.cpu) as f64 / (now.cpu_time - before.cpu_time) as f64
                    })
                    .sum(),
            );
            self.previous_cpu = readings;
        }
        Ok(())
    }

    fn coverage(&self) -> (f64, f64) {
        let cpu = self
            .previous_cpu
            .iter()
            .zip(&self.first_cpu)
            .map(|(last, first)| (last.cpu_time - first) as f64 / 1e9)
            .reduce(f64::min)
            .unwrap_or(0.0);
        let memory = self
            .rss
            .first()
            .zip(self.rss.last())
            .map_or(0.0, |(first, last)| {
                last.times
                    .iter()
                    .zip(&first.times)
                    .map(|(last, first)| (last - first) as f64 / 1e9)
                    .reduce(f64::min)
                    .unwrap_or(0.0)
            });
        (cpu, memory)
    }
}

pub(super) struct Observations {
    targets: Vec<Target>,
    window_start: i128,
    latest: Vec<Reading>,
    groups: [GroupObservations; 3],
}

impl Observations {
    pub fn new(targets: Vec<Target>, window_start: jiff::Timestamp) -> Result<Self, String> {
        let mut keys = std::collections::HashSet::new();
        if !targets
            .iter()
            .any(|target| target.group == Group::ControlPlane)
            || targets
                .iter()
                .any(|target| !keys.insert((&target.uid, &target.container)))
        {
            return Err("resource targets must be unique and include Hub/Controller".into());
        }
        let groups = std::array::from_fn(|index| GroupObservations {
            targets: targets
                .iter()
                .filter(|target| target.group.index() == index)
                .count(),
            ..GroupObservations::default()
        });
        Ok(Self {
            targets,
            window_start: window_start.as_nanosecond(),
            latest: vec![],
            groups,
        })
    }

    pub fn push(&mut self, summaries: &[Value]) -> Result<(), String> {
        let mut readings = Vec::new();
        for target in &self.targets {
            let matches: Vec<_> = summaries
                .iter()
                .flat_map(|summary| summary["pods"].as_array().into_iter().flatten())
                .filter(|pod| pod["podRef"]["uid"].as_str() == Some(&target.uid))
                .flat_map(|pod| pod["containers"].as_array().into_iter().flatten())
                .filter(|container| container["name"].as_str() == Some(&target.container))
                .collect();
            let [value] = matches.as_slice() else {
                return Err("missing or duplicate Pod UID/container statistic".into());
            };
            readings.push(Reading {
                cpu_time: timestamp(&value["cpu"]["time"], "CPU")?,
                memory_time: timestamp(&value["memory"]["time"], "memory")?,
                cpu: value["cpu"]["usageCoreNanoSeconds"]
                    .as_u64()
                    .ok_or("missing CPU cumulative counter")?,
                rss: value["memory"]["rssBytes"]
                    .as_u64()
                    .ok_or("missing RSS bytes")?,
            });
        }
        if readings.iter().zip(&self.latest).any(|(now, before)| {
            now.cpu_time < before.cpu_time
                || now.memory_time < before.memory_time
                || now.cpu < before.cpu
        }) {
            return Err("resource timestamp regressed or CPU counter reset".into());
        }
        for (index, group) in self
            .groups
            .iter_mut()
            .enumerate()
            .filter(|(_, group)| group.targets > 0)
        {
            let selected = readings
                .iter()
                .zip(&self.targets)
                .filter(|(_, target)| target.group.index() == index)
                .map(|(reading, _)| *reading)
                .collect();
            group.push(selected, self.window_start)?;
        }
        self.latest = readings;
        Ok(())
    }

    pub fn covered_seconds(&self) -> f64 {
        self.groups
            .iter()
            .filter(|group| group.targets > 0)
            .map(|group| {
                let (cpu, memory) = group.coverage();
                cpu.min(memory)
            })
            .reduce(f64::min)
            .unwrap_or(0.0)
    }

    pub fn report(
        &self,
        window: &str,
        enforce_idle: bool,
        elapsed: Duration,
    ) -> Result<String, String> {
        if elapsed < Duration::from_secs(WINDOW_SECONDS)
            || self.covered_seconds() < WINDOW_SECONDS as f64
        {
            return Err(format!(
                "resource window requires {WINDOW_SECONDS} elapsed seconds and CPU/memory coverage for every target"
            ));
        }
        let mut output = format!(
            "{window}: elapsed_seconds={:.3} cpu_measurement=sum_of_observed_per_container_interval_average_rates",
            elapsed.as_secs_f64()
        );
        let mut exceeded = false;
        for (kind, name) in [
            (Group::ControlPlane, "control_plane"),
            (Group::OtherProduct, "other_spacesuit"),
            (Group::Infrastructure, "infrastructure_pod_containers"),
        ] {
            let group = &self.groups[kind.index()];
            output.push_str(&format!(" {name}_targets={}", group.targets));
            if group.targets == 0 {
                continue;
            }
            let (cpu_seconds, memory_seconds) = group.coverage();
            let cpu = distribution(group.cpu.iter().copied());
            let intervals = group.cpu_interval_seconds.expect("accepted CPU intervals");
            let rss = distribution(group.rss.iter().map(|sample| sample.value as f64));
            output.push_str(&format!(" {name}_cpu_coverage_seconds={cpu_seconds:.3} {name}_memory_coverage_seconds={memory_seconds:.3} {name}_cpu_samples={} {name}_rss_snapshots={} {name}_cpu_duplicate_intervals={} {name}_memory_duplicate_snapshots={}",
                group.cpu.len(), group.rss.len(), group.cpu_duplicates, group.memory_duplicates));
            output.push_str(&format!(
                " {name}_cpu_counter_interval_seconds_min_max={:.3},{:.3}",
                intervals[0], intervals[1]
            ));
            output.push_str(&format!(" {name}_cpu_cores_p50_p95_max={:.6},{:.6},{:.6} {name}_rss_bytes_p50_p95_max={:.0},{:.0},{:.0}",
                cpu[0], cpu[1], cpu[2], rss[0], rss[1], rss[2]));
            exceeded |= enforce_idle
                && kind == Group::ControlPlane
                && (cpu[1] > CPU_LIMIT || rss[2] > RSS_LIMIT as f64);
        }
        if exceeded {
            return Err(format!(
                "idle Hub/Controller resource budget exceeded: {output}"
            ));
        }
        Ok(output)
    }
}

fn timestamp(value: &Value, metric: &str) -> Result<i128, String> {
    value
        .as_str()
        .ok_or_else(|| format!("missing {metric} timestamp"))?
        .parse::<jiff::Timestamp>()
        .map(|time| time.as_nanosecond())
        .map_err(|_| format!("invalid {metric} timestamp"))
}

fn distribution(values: impl Iterator<Item = f64>) -> [f64; 3] {
    let mut values: Vec<_> = values.collect();
    values.sort_by(f64::total_cmp);
    [
        values[(values.len() * 50).div_ceil(100) - 1],
        values[(values.len() * 95).div_ceil(100) - 1],
        values[values.len() - 1],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use Group::{ControlPlane, Infrastructure, OtherProduct};
    use serde_json::json;

    fn target(uid: &str, group: Group) -> Target {
        Target {
            uid: uid.into(),
            container: "main".into(),
            group,
        }
    }

    fn time(seconds: u64) -> jiff::Timestamp {
        jiff::Timestamp::from_second(seconds as i64).unwrap()
    }

    fn counter(cores: f64, seconds: u64) -> u64 {
        (cores * seconds as f64 * 1e9) as u64
    }

    fn sample(uid: &str, seconds: u64, cpu: u64, rss: u64) -> Value {
        let time = time(seconds).to_string();
        json!({"pods": [{"podRef": {"uid": uid}, "containers": [{"name": "main",
            "cpu": {"time": time, "usageCoreNanoSeconds": cpu},
            "memory": {"time": time, "rssBytes": rss}}]}]})
    }

    #[test]
    fn combined_cpu_skips_partial_duplicates_and_keeps_groups_separate() -> Result<(), String> {
        let mut obs = Observations::new(
            vec![
                target("h", ControlPlane),
                target("c", ControlPlane),
                target("o", OtherProduct),
                target("i", Infrastructure),
            ],
            time(0),
        )?;
        let (control_rate, other_rate, infrastructure_rate) = (0.1, 2.0, 1.0);
        let mut values = [
            sample("h", 0, 0, 400),
            sample("c", 0, 0, 600),
            sample("o", 0, 0, 4000),
            sample("i", 0, 0, 2000),
        ];
        obs.push(&values)?;
        values[0] = sample(
            "h",
            WINDOW_SECONDS / 10,
            counter(control_rate, WINDOW_SECONDS / 10),
            500,
        );
        obs.push(&values)?;
        assert!(obs.groups[0].cpu.is_empty());
        assert_eq!(
            (obs.covered_seconds(), obs.groups[0].cpu_duplicates),
            (0.0, 1)
        );
        assert_eq!(obs.groups[0].memory_duplicates, 1);
        values[0] = sample("h", WINDOW_SECONDS / 5, 1, 500);
        assert!(obs.push(&values).is_err()); // Reset after an unaccepted partial sample.
        obs.push(&[
            sample(
                "h",
                WINDOW_SECONDS,
                counter(control_rate, WINDOW_SECONDS),
                500,
            ),
            sample(
                "c",
                WINDOW_SECONDS,
                counter(control_rate, WINDOW_SECONDS),
                700,
            ),
            sample(
                "o",
                WINDOW_SECONDS,
                counter(other_rate, WINDOW_SECONDS),
                2 * RSS_LIMIT,
            ),
            sample(
                "i",
                WINDOW_SECONDS,
                counter(infrastructure_rate, WINDOW_SECONDS),
                3000,
            ),
        ])?;
        assert_eq!(obs.covered_seconds(), WINDOW_SECONDS as f64);
        assert_eq!(obs.groups[0].cpu, vec![2.0 * control_rate]);
        assert_eq!(
            obs.groups[0].cpu_interval_seconds,
            Some([WINDOW_SECONDS as f64; 2])
        );
        assert_eq!(obs.groups[1].cpu, vec![other_rate]);
        assert_eq!(obs.groups[2].cpu, vec![infrastructure_rate]);
        assert_eq!(obs.groups[0].rss.last().unwrap().value, 1200);
        assert!(
            obs.report("idle", true, Duration::from_secs(WINDOW_SECONDS))
                .is_ok()
        );
        Ok(())
    }

    #[test]
    fn missing_replaced_duplicated_and_regressing_statistics_fail() -> Result<(), String> {
        let mut obs = Observations::new(vec![target("hub", ControlPlane)], time(0))?;
        let original = sample("hub", WINDOW_SECONDS / 10, 10, 1);
        obs.push(std::slice::from_ref(&original))?;
        for field in [
            "/podRef/uid",
            "/containers/0/name",
            "/containers/0/cpu/time",
            "/containers/0/cpu/usageCoreNanoSeconds",
            "/containers/0/memory/time",
            "/containers/0/memory/rssBytes",
        ] {
            let mut missing = original.clone();
            *missing["pods"][0].pointer_mut(field).unwrap() = Value::Null;
            assert!(obs.push(&[missing]).is_err());
        }
        assert!(obs.push(&[original.clone(), original]).is_err());
        assert!(obs.push(&[sample("hub", 0, 20, 1)]).is_err());
        assert!(
            obs.report("idle", true, Duration::from_secs(WINDOW_SECONDS))
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn memory_coverage_is_independent_for_every_target_and_cannot_regress() -> Result<(), String> {
        let mut obs = Observations::new(
            vec![target("hub", ControlPlane), target("infra", Infrastructure)],
            time(0),
        )?;
        let baseline = [sample("hub", 0, 0, 100), sample("infra", 0, 0, 200)];
        obs.push(&baseline)?;
        let control_rate = 0.1;
        let mut fresh = [
            sample(
                "hub",
                WINDOW_SECONDS,
                counter(control_rate, WINDOW_SECONDS),
                100,
            ),
            sample("infra", WINDOW_SECONDS, 0, 200),
        ];
        let memory_time = "/pods/0/containers/0/memory/time";
        *fresh[1].pointer_mut(memory_time).unwrap() =
            baseline[1].pointer(memory_time).unwrap().clone();
        obs.push(&fresh)?;
        assert_eq!(obs.groups[2].coverage(), (WINDOW_SECONDS as f64, 0.0));
        assert_eq!(obs.covered_seconds(), 0.0);
        assert_eq!(obs.groups[2].memory_duplicates, 1);
        assert!(
            obs.report("idle", true, Duration::from_secs(WINDOW_SECONDS))
                .is_err()
        );
        fresh[1] = sample("infra", WINDOW_SECONDS, 0, 200);
        obs.push(&fresh)?;
        assert_eq!(obs.covered_seconds(), WINDOW_SECONDS as f64);
        assert_eq!(obs.groups[0].cpu_duplicates, 1);
        assert!(
            obs.report("idle", true, Duration::from_secs(WINDOW_SECONDS))
                .is_ok()
        );
        *fresh[1].pointer_mut(memory_time).unwrap() = json!(time(WINDOW_SECONDS - 1).to_string());
        assert!(obs.push(&fresh).is_err());
        Ok(())
    }

    #[test]
    fn idle_limits_are_independent_and_require_ten_minutes() -> Result<(), String> {
        let cpu = counter(CPU_LIMIT, WINDOW_SECONDS);
        for (cpu_counter, bytes, passes) in [
            (cpu, RSS_LIMIT, true),
            (cpu + 1, RSS_LIMIT, false),
            (cpu, RSS_LIMIT + 1, false),
        ] {
            let mut obs = Observations::new(vec![target("hub", ControlPlane)], time(0))?;
            obs.push(&[sample("hub", 0, 0, RSS_LIMIT)])?;
            obs.push(&[sample(
                "hub",
                WINDOW_SECONDS - 1,
                counter(CPU_LIMIT, WINDOW_SECONDS - 1),
                RSS_LIMIT,
            )])?;
            assert!(
                obs.report("idle", true, Duration::from_secs(WINDOW_SECONDS))
                    .is_err()
            );
            obs.push(&[sample("hub", WINDOW_SECONDS, cpu_counter, bytes)])?;
            assert_eq!(
                obs.report("idle", true, Duration::from_secs(WINDOW_SECONDS))
                    .is_ok(),
                passes
            );
            assert!(
                obs.report("active", false, Duration::from_secs(WINDOW_SECONDS))
                    .is_ok()
            );
        }
        assert_eq!(
            distribution([1.0, 3.0, 2.0, 4.0].into_iter()),
            [2.0, 4.0, 4.0]
        );
        Ok(())
    }

    #[test]
    fn slow_infrastructure_does_not_smooth_control_plane_bursts() -> Result<(), String> {
        let mut obs = Observations::new(
            vec![target("hub", ControlPlane), target("infra", Infrastructure)],
            time(0),
        )?;
        obs.push(&[sample("hub", 0, 0, 1), sample("infra", 0, 0, 1)])?;
        let (interval, burst_rate) = (10, 0.4);
        let mut cumulative_cpu = 0;
        for step in 1..=WINDOW_SECONDS / interval {
            if step % 2 == 1 {
                cumulative_cpu += counter(burst_rate, interval);
            }
            obs.push(&[
                sample("hub", step * interval, cumulative_cpu, 1),
                sample("infra", step / 2 * (2 * interval), 0, 1),
            ])?;
        }
        assert_eq!(obs.covered_seconds(), WINDOW_SECONDS as f64);
        assert_eq!(
            obs.groups[0].cpu_interval_seconds,
            Some([interval as f64; 2])
        );
        assert_eq!(
            obs.groups[2].cpu_interval_seconds,
            Some([(2 * interval) as f64; 2])
        );
        assert_eq!(
            distribution(obs.groups[0].cpu.iter().copied()),
            [0.0, burst_rate, burst_rate]
        );
        assert!(
            obs.report("idle", true, Duration::from_secs(WINDOW_SECONDS))
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn stale_first_telemetry_and_short_wall_time_cannot_supply_a_full_window() -> Result<(), String>
    {
        let mut obs = Observations::new(vec![target("hub", ControlPlane)], time(WINDOW_SECONDS))?;
        obs.push(&[sample("hub", 0, 0, 1)])?;
        obs.push(&[sample("hub", WINDOW_SECONDS, 0, 1)])?;
        assert_eq!(obs.covered_seconds(), 0.0);
        assert!(obs.groups[0].cpu.is_empty());
        assert_eq!(obs.groups[0].rss.len(), 1);
        obs.push(&[sample("hub", 2 * WINDOW_SECONDS, 0, 1)])?;
        assert_eq!(obs.covered_seconds(), WINDOW_SECONDS as f64);
        assert!(obs.report("idle", true, Duration::from_secs(5)).is_err());
        assert!(
            obs.report("idle", true, Duration::from_secs(WINDOW_SECONDS - 1))
                .is_err()
        );
        assert!(
            obs.report("idle", true, Duration::from_secs(WINDOW_SECONDS))
                .is_ok()
        );
        Ok(())
    }
}
