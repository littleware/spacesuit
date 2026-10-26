//! Bounded interpretation of local Git's clone counters. Raw output stays private.
use spacesuit_core::{
    backend::{
        ClonePhase, CloneProgress, LaunchProgressEvent, LaunchProgressObserver, LaunchStage,
    },
    process::StderrObserver,
};

const MAX_LINE_BYTES: usize = 512;

pub(super) struct Observation(LaunchProgressObserver);

impl Observation {
    pub(super) fn new(
        arguments: &mut Vec<String>,
        observer: Option<&LaunchProgressObserver>,
    ) -> Option<Self> {
        let observer = observer.filter(|_| arguments.first().is_some_and(|arg| arg == "clone"))?;
        LaunchStage::CloningRepository.report(Some(observer));
        arguments.insert(1, "--progress".to_owned());
        Some(Self(observer.clone()))
    }

    pub(super) fn stderr_observer(&self) -> StderrObserver {
        let observer = self.0.clone();
        let mut parser = Parser::default();
        Box::new(move |bytes| {
            parser.push(bytes, &mut |value| {
                observer(Some(LaunchProgressEvent::Clone(value)))
            })
        })
    }
}

impl Drop for Observation {
    fn drop(&mut self) {
        (self.0)(None);
    }
}

#[derive(Default)]
struct Parser {
    line: Vec<u8>,
    overlong: bool,
    last: Option<CloneProgress>,
}

impl Parser {
    fn push(&mut self, bytes: &[u8], emit: &mut impl FnMut(CloneProgress)) {
        for byte in bytes {
            if matches!(byte, b'\r' | b'\n') {
                if !self.overlong
                    && let Some(progress) = parse(&self.line)
                    && self.last != Some(progress)
                {
                    self.last = Some(progress);
                    emit(progress);
                }
                self.line.clear();
                self.overlong = false;
            } else if !self.overlong {
                if self.line.len() == MAX_LINE_BYTES {
                    self.line.clear();
                    self.overlong = true;
                } else {
                    self.line.push(*byte);
                }
            }
        }
    }
}

fn parse(line: &[u8]) -> Option<CloneProgress> {
    let line = std::str::from_utf8(line).ok()?;
    let (phase, counts) = if let Some(counts) = line.strip_prefix("Receiving objects:") {
        (ClonePhase::Receiving, counts)
    } else {
        (
            ClonePhase::Resolving,
            line.strip_prefix("Resolving deltas:")?,
        )
    };
    let (percent, counts) = counts.trim_start().split_once("% (")?;
    if percent.parse::<u8>().ok()? > 100 {
        return None;
    }
    let (counts, _) = counts.split_once(')')?;
    let (completed, total) = counts.split_once('/')?;
    let progress = CloneProgress {
        phase,
        completed: completed.parse().ok()?,
        total: total.parse().ok()?,
    };
    progress.is_valid().then_some(progress)
}

#[cfg(test)]
// TC-ACC-HOST-CONTROL-002 / FR-HOST-CONTROL-010-RUNTIME-LAUNCH.
mod tests {
    use super::*;

    #[test]
    fn fragmented_counters_emit_only_numeric_progress_and_clear_at_clone_end() {
        let observed = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let capture = observed.clone();
        let observer: LaunchProgressObserver = std::sync::Arc::new(move |value| {
            capture.lock().unwrap().push(value);
        });
        let mut arguments = vec!["clone".to_owned(), "private-repository".to_owned()];
        let observation = Observation::new(&mut arguments, Some(&observer)).unwrap();
        let mut stderr = observation.stderr_observer();
        stderr(b"Cloning into 'private-path'...\nremote: untrusted text\nReceiving obj");
        stderr(b"ects:  25% (2/8), 1 KiB | 1 MiB/s\rReceiving objects: 25% (2/8)\r");
        stderr(b"Resolving deltas: 100% (3/3), done.\n");
        drop(stderr);
        drop(observation);
        assert_eq!(arguments[1], "--progress");
        assert_eq!(
            *observed.lock().unwrap(),
            [
                Some(LaunchProgressEvent::Stage(LaunchStage::CloningRepository)),
                Some(LaunchProgressEvent::Clone(CloneProgress {
                    phase: ClonePhase::Receiving,
                    completed: 2,
                    total: 8
                })),
                Some(LaunchProgressEvent::Clone(CloneProgress {
                    phase: ClonePhase::Resolving,
                    completed: 3,
                    total: 3
                })),
                None,
            ]
        );
    }

    #[test]
    fn invalid_and_overlong_lines_do_not_poison_later_counters() {
        let mut parser = Parser::default();
        let mut observed = Vec::new();
        for line in [
            "Receiving objects: 50% (1/0)\r",
            "Receiving objects: 101% (2/1)\r",
            "Receiving objects: bad% (1/2)\r",
            "remote: Receiving objects: 50% (1/2)\r",
            "Receiving objects: 50% (18446744073709551616/2)\r",
        ] {
            parser.push(line.as_bytes(), &mut |value| observed.push(value));
        }
        parser.push(&vec![b'x'; MAX_LINE_BYTES + 1], &mut |value| {
            observed.push(value)
        });
        parser.push(b"Receiving objects: 50% (1/2)\r", &mut |value| {
            observed.push(value)
        });
        assert!(observed.is_empty());
        parser.push(b"Receiving objects: 50% (1/2)\r", &mut |value| {
            observed.push(value)
        });
        assert_eq!(
            observed,
            [CloneProgress {
                phase: ClonePhase::Receiving,
                completed: 1,
                total: 2
            }]
        );
    }
}
