//! Bounded metadata-only diagnostics for representative K25 invocations.
use super::*;
use spacesuit_core::process::supervise_process;
use std::{io::Read, thread::JoinHandle};

pub(super) const LIMIT: usize = 4 * 1024 * 1024;

pub(super) fn command(program: &str, arguments: &[&str], capture: Option<&mut Vec<u8>>) -> Vec<u8> {
    let Some(capture) = capture else {
        return super::super::command(program, arguments, true);
    };
    capture.clear();
    let command = fixture_command(program, arguments);
    let limits =
        SupervisionLimits::new(LIMIT as u64, LIMIT as u64, Duration::from_secs(300)).unwrap();
    let path = std::env::temp_dir().join(unique_id("spacesuit-profile").unwrap().as_str());
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path);
    let Ok(file) = file else {
        partial("command", "native", "profile-file-unavailable");
        return super::super::command(program, arguments, true);
    };
    drop(file);
    let output = command
        .env("SPACESUIT_PROFILE", "1")
        .env("SPACESUIT_PROFILE_FILE", path.as_os_str())
        .run_supervised_secret(
            zeroize::Zeroizing::default(),
            limits,
            CancellationToken::default(),
        );
    let mut bytes = Vec::new();
    let read = std::fs::File::open(&path)
        .and_then(|file| file.take((LIMIT + 1) as u64).read_to_end(&mut bytes));
    let removed = std::fs::remove_file(&path);
    removed.expect("task-owned profile file cleanup failed");
    let output = output.expect("profiled command could not be supervised");
    if read.is_err()
        || output.stderr.split(|byte| *byte == b'\n').any(|line| {
            matches!(
                line,
                b"spacesuit-profile-unavailable" | b"spacesuit-profile-truncated"
            )
        })
    {
        partial("command", "native", "profile-metadata-unavailable");
        bytes.clear();
    }
    *capture = bytes;
    assert_eq!(
        output.termination,
        SupervisedTermination::Natural,
        "profiled command did not complete"
    );
    assert_eq!(
        output.process,
        NativeProcessTermination::Exit { exit_code: 0 },
        "profiled command failed; private output discarded"
    );
    output.stdout
}

fn record(line: &[u8]) -> Result<Option<BTreeMap<&str, &str>>, &'static str> {
    if !line.starts_with(b"spacesuit-profile") {
        return Ok(None);
    }
    if !line.ends_with(b"\n") {
        return Err("unterminated profile record");
    }
    let line = std::str::from_utf8(line).map_err(|_| "invalid profile encoding")?;
    let fields = line
        .strip_prefix("spacesuit-profile ")
        .ok_or("incomplete profile capture")?;
    let mut parsed = BTreeMap::new();
    for field in fields.split_whitespace() {
        let (key, value) = field.split_once('=').ok_or("invalid profile field")?;
        if parsed.insert(key, value).is_some() {
            return Err("duplicate profile field");
        }
    }
    if parsed.len() != 7 {
        return Err("invalid profile shape");
    }
    for key in ["scope", "action"] {
        let value = parsed.get(key).ok_or("missing profile label")?;
        if value.is_empty()
            || value.len() > 80
            || !value
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-_".contains(&b))
        {
            return Err("invalid static profile label");
        }
    }
    for key in ["pid", "start_us", "wall_us", "duration_us", "http_status"] {
        parsed
            .get(key)
            .ok_or("missing profile number")?
            .parse::<u128>()
            .map_err(|_| "invalid profile number")?;
    }
    let number = |key| parsed[key].parse::<u128>().unwrap();
    if number("wall_us")
        .checked_add(number("duration_us"))
        .is_none()
        || !(number("http_status") == 0 || (100..=599).contains(&number("http_status")))
    {
        return Err("invalid profile interval or status");
    }
    Ok(Some(parsed))
}

pub(super) fn partial(label: &str, source: &str, reason: &str) {
    eprintln!(
        "K25 profile_command={label} source={source} diagnostic=PARTIAL reason={reason}; product_result_independent=true"
    );
}

fn invocation_range(bytes: &[u8], result: &Value) -> Result<[f64; 2], &'static str> {
    let markers: Vec<_> = bytes
        .split_inclusive(|b| *b == b'\n')
        .map(record)
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .filter(|r| r["scope"] == "native-client" && r["action"] == "invoke-interactive")
        .collect();
    let pid = result["spacesuitProcessId"]
        .as_u64()
        .filter(|pid| *pid > 0)
        .ok_or("native-invocation-pid-unavailable")?;
    if markers.len() != 1 || markers[0]["pid"].parse::<u64>().ok() != Some(pid) {
        return Err("native-invocation-marker-unavailable");
    }
    let number = |key: &str| {
        result[key]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .ok_or("invalid-native-timing-anchor")
    };
    let (start_before, start_after) = (number("startBeforeMs")?, number("startAfterMs")?);
    let (ready_before, ready_after) = (number("readyBeforeMs")?, number("readyAfterMs")?);
    let ordered = [
        0.0,
        start_before,
        start_after,
        number("configuredThreadMs")?,
        number("statusSubmittedMs")?,
        number("readyMs")?,
        ready_before,
        ready_after,
        105_000.0,
    ];
    if !ordered.windows(2).all(|pair| pair[0] <= pair[1]) {
        return Err("unordered-native-timing-anchors");
    }
    let elapsed_utc = number("readyUtcMs")? - number("startUtcMs")?;
    // Each UTC read floors to milliseconds. Its real value is within [v,v+1).
    if ready_before - start_after > elapsed_utc + 1.0
        || ready_after - start_before < elapsed_utc - 1.0
    {
        return Err("native-clock-anchor-inconsistent");
    }
    let marker_ms = markers[0]["wall_us"].parse::<u128>().unwrap() as f64 / 1000.0;
    let delta = marker_ms - number("startUtcMs")?;
    let range = [start_before + delta - 1.0, start_after + delta];
    if !range.iter().all(|v| v.is_finite())
        || range[0] < 0.0
        || range[0] > range[1]
        || range[1] > number("configuredThreadMs")?
    {
        return Err("native-marker-outside-observed-startup");
    }
    Ok(range)
}

#[cfg(windows)]
pub(super) fn native_timing(bytes: &[u8], result: &Value) {
    let [before_min, before_max] = match invocation_range(bytes, result) {
        Ok(range) => range,
        Err(reason) => return partial("codex-attachment", "native", reason),
    };
    let footer = result["configuredThreadMs"].as_f64().unwrap();
    let status = result["statusSubmittedMs"].as_f64().unwrap();
    let ready = result["readyMs"].as_f64().unwrap();
    eprintln!(
        "K25 native_attachment pre_native_min_ms={before_min:.3} pre_native_max_ms={before_max:.3} native_and_lazy_transport_to_observed_footer_min_ms={:.3} native_and_lazy_transport_to_observed_footer_max_ms={:.3} observed_footer_to_status_ms={:.3} status_to_ready_ms={:.3} footer_poll_ms=10 marker_pid_verified=true utc_anchor_consistent=true",
        footer - before_max,
        footer - before_min,
        status - footer,
        ready - status
    );
}

pub(super) fn report(label: &str, source: &str, bytes: &[u8]) -> bool {
    if bytes.len() >= LIMIT {
        partial(label, source, "profile-byte-limit");
        return false;
    }
    let mut counts = BTreeMap::<(&str, &str, u128), (u64, u128)>::new();
    let mut processes = std::collections::BTreeSet::new();
    let mut records = 0;
    let mut first_wall = None::<u128>;
    let mut last_wall = 0;
    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
        let fields = match record(line) {
            Ok(Some(fields)) => fields,
            Ok(None) => continue,
            Err(reason) => {
                partial(label, source, reason);
                return false;
            }
        };
        let name = |key| fields[key];
        let numeric = |key| {
            fields[key]
                .parse::<u128>()
                .expect("invalid numeric profile field")
        };
        processes.insert(numeric("pid"));
        let _start = numeric("start_us");
        let start = numeric("wall_us");
        let duration = numeric("duration_us");
        first_wall = Some(first_wall.map_or(start, |first| first.min(start)));
        last_wall = last_wall.max(start + duration);
        let status = numeric("http_status");
        let count = counts
            .entry((name("scope"), name("action"), status))
            .or_default();
        count.0 += 1;
        let Some(total) = count.1.checked_add(duration) else {
            partial(label, source, "profile-duration-overflow");
            return false;
        };
        count.1 = total;
        records += 1;
    }
    if records == 0 {
        partial(label, source, "no-profile-records-observed");
        return false;
    }
    eprintln!(
        "K25 profile_command={label} source={source} records={records} coverage=observed_only processes={} first_wall_us={first_wall:?} last_wall_us={last_wall} counting=http_scope_requests_other_scopes_logical_operations durations=nested_not_additive controller_window_may_include_background={}",
        processes.len(),
        source == "controller"
    );
    for ((scope, action, status), (calls, duration)) in counts {
        eprintln!(
            "K25 profile_command={label} source={source} scope={scope} action={action} http_status={status} calls={calls} total_ms={:.3}",
            duration as f64 / 1000.0
        );
    }
    true
}

/// One ephemeral diagnostic stream. Extended unprofiled measurements do not use it.
pub(super) struct ControllerCapture {
    cancellation: CancellationToken,
    worker: Option<
        JoinHandle<
            Result<
                spacesuit_core::process::SupervisedProcessOutcome,
                spacesuit_core::host_control::HostControlError,
            >,
        >,
    >,
    namespace: String,
    before: Value,
}
impl ControllerCapture {
    pub(super) fn start(fixture: &InstalledFixture, before: &Value) -> Self {
        let namespace = fixture.deployment.system_namespace.name.as_str().to_owned();
        let cancellation = CancellationToken::default();
        let child = fixture_command(
            "kubectl",
            &[
                "--context",
                &setting("SPACESUIT_K8S_TEST_CONTEXT"),
                "logs",
                "--follow",
                "-n",
                &namespace,
                before["metadata"]["name"].as_str().unwrap(),
                "-c",
                "controller",
                // SinceTime loses subsecond precision in Kubernetes query
                // serialization and can replay prior-operation completions.
                // Tail zero skips existing lines while follow stays live.
                "--tail=0",
            ],
        )
        .spawn_piped();
        let cancelled = cancellation.clone();
        let worker = child.ok().map(|child| {
            std::thread::spawn(move || {
                supervise_process(
                    child,
                    Some(Vec::new()),
                    SupervisionLimits::new(LIMIT as u64, LIMIT as u64, Duration::from_secs(610))
                        .unwrap()
                        .with_drain_timeout(Duration::from_secs(5))
                        .unwrap(),
                    cancelled,
                )
            })
        });
        if worker.is_none() {
            partial(
                "controller-window",
                "controller",
                "subscription-unavailable",
            );
        }
        Self {
            cancellation,
            worker,
            namespace,
            before: before.clone(),
        }
    }

    pub(super) fn finish(mut self) -> Vec<u8> {
        // Product completion ends observation. Other clients may use this
        // Controller, so its aggregate counts cannot be paired with one CLI.
        self.cancellation.cancel();
        let outcome = self
            .worker
            .take()
            .and_then(|worker| worker.join().ok())
            .and_then(Result::ok);
        let window = match outcome {
            Some(outcome)
                if outcome.termination == SupervisedTermination::Cancelled
                    && outcome.retained_bytes < LIMIT as u64
                    && outcome.stderr.is_empty() =>
            {
                outcome.stdout
            }
            _ => {
                partial(
                    "controller-window",
                    "controller",
                    "bounded-stream-unavailable",
                );
                Vec::new()
            }
        };
        let after = kubectl(&[
            "get",
            "pod",
            self.before["metadata"]["name"].as_str().unwrap(),
            "-n",
            &self.namespace,
        ]);
        assert_eq!(after["metadata"]["uid"], self.before["metadata"]["uid"]);
        assert_eq!(
            after["status"]["containerStatuses"][0]["restartCount"],
            self.before["status"]["containerStatuses"][0]["restartCount"]
        );
        eprintln!(
            "K25 controller_profile_stream coverage=observed_window observed_bytes={} request_attribution=unavailable raw_retained=false",
            window.len()
        );
        window
    }
}
impl Drop for ControllerCapture {
    fn drop(&mut self) {
        self.cancellation.cancel();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADMIN: &[u8] = b"spacesuit-profile scope=controller-request action=admin pid=42 start_us=1 wall_us=1000100000 duration_us=2 http_status=0\n";
    const QUOTA: &[u8] = b"spacesuit-profile scope=controller-request action=admin-quota pid=42 start_us=1 wall_us=1000100000 duration_us=2 http_status=0\n";
    const INVALID: &[u8] = b"spacesuit-profile scope=controller-request action=admin-invalid pid=42 start_us=1 wall_us=1000100000 duration_us=2 http_status=0\n";
    const INVOCATION: &[u8] = b"spacesuit-profile scope=native-client action=invoke-interactive pid=42 start_us=1 wall_us=1000100000 duration_us=2 http_status=0\n";

    #[test]
    fn background_counts_are_observations_and_metadata_gaps_are_partial() {
        let background = [ADMIN, ADMIN, ADMIN, ADMIN, QUOTA, INVALID].concat();
        assert!(report("start-and-proof", "controller", &background));
        // The native file can contain different logical and transport counts;
        // reporting must not turn their discrepancy into a product failure.
        let native = b"spacesuit-profile scope=controller-admin action=admin pid=42 start_us=1 wall_us=1000100000 duration_us=2 http_status=0\n";
        assert!(report("launch", "native", native));
        assert!(!report("ssh-attachment", "native", &[]));
        assert!(!report("ssh-attachment", "controller", &[]));
        assert!(record(&ADMIN[..ADMIN.len() - 1]).is_err());
        let malformed = b"spacesuit-profile scope=controller-request action=admin pid=invalid start_us=1 wall_us=2 duration_us=3 http_status=0\n";
        assert!(!report("launch", "native", malformed));
        assert!(!report(
            "launch",
            "native",
            b"spacesuit-profile-unavailable\n"
        ));
        assert!(!report("launch", "native", &ADMIN[..ADMIN.len() - 1]));
        assert!(!report("launch", "native", &vec![b' '; LIMIT]));
    }

    #[test]
    fn native_marker_uses_floor_quantization_and_rejects_bad_anchors() {
        let result = json!({"spacesuitProcessId":42, "startBeforeMs":0.1, "startUtcMs":1_000_000.0, "startAfterMs":0.2,
            "configuredThreadMs":150.0, "statusSubmittedMs":170.0, "readyMs":200.0,
            "readyBeforeMs":200.1, "readyUtcMs":1_000_200.0, "readyAfterMs":200.2});
        assert_eq!(
            invocation_range(INVOCATION, &result).unwrap(),
            [99.1, 100.2]
        );
        assert!(invocation_range(&[INVOCATION, INVOCATION].concat(), &result).is_err());
        for (key, value) in [
            ("spacesuitProcessId", 43.0),
            ("readyUtcMs", 1_000_210.0),
            ("configuredThreadMs", 90.0),
            ("startBeforeMs", -1.0),
            ("statusSubmittedMs", 201.0),
        ] {
            let mut invalid = result.clone();
            invalid[key] = json!(value);
            assert!(invocation_range(INVOCATION, &invalid).is_err());
        }
    }
}
