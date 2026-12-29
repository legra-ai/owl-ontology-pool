//! Thrash detection: reload time crowding out useful work.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use owl_structural_model::{ApproxBytes, MemoryBudget, OntologyId, RegistryError, ThrashReport};

use super::FaultResponse;

/// The fixed thrash rule of [`ContentPool`](crate::ContentPool).
///
/// For each content, the pool keeps the reloads that ended within a trailing
/// window. The window is [`WINDOW_LOAD_MULTIPLE`](Self::WINDOW_LOAD_MULTIPLE)
/// times the ontology's latest measured load time, but never shorter than
/// [`MIN_WINDOW`](Self::MIN_WINDOW), so a 2 ms vocabulary and a 40 s upper
/// ontology are judged on their own scale. When at least
/// [`MIN_RELOADS`](Self::MIN_RELOADS) reloads in the window took more than
/// [`SHARE_PERCENT`](Self::SHARE_PERCENT) percent of the window's wall time,
/// the pool is thrashing on that ontology.
///
/// For scale: 1000 reloads of a 5 ms ontology within 5 s spend all of every
/// one-second window reloading, far past the share. Visiting a closure in
/// dependency order reloads each ontology at most once and never trips it.
///
/// There is no knob: the constants are part of the implementation.
#[derive(Debug, Clone, Copy)]
pub struct ThrashPolicy;

impl ThrashPolicy {
    /// The share of wall time, in percent, that reloads may take.
    pub const SHARE_PERCENT: u32 = 10;
    /// The window in multiples of the ontology's latest load time.
    pub const WINDOW_LOAD_MULTIPLE: u32 = 50;
    /// The shortest window.
    pub const MIN_WINDOW: Duration = Duration::from_secs(1);
    /// Fewer reloads than this within a window never count as thrashing.
    pub const MIN_RELOADS: usize = 4;
    /// The most reloads remembered per content. A window holding this many
    /// reloads is always past the share, so detection fires before the cap.
    const MAX_REMEMBERED: usize = 4096;

    fn window(load_time: Duration) -> Duration {
        load_time
            .saturating_mul(Self::WINDOW_LOAD_MULTIPLE)
            .max(Self::MIN_WINDOW)
    }

    fn exceeds_share(spent: Duration, window: Duration) -> bool {
        spent.saturating_mul(100) > window.saturating_mul(Self::SHARE_PERCENT)
    }
}

/// The reload history of one content.
#[derive(Debug, Default)]
pub(super) struct ThrashMonitor {
    // bounded: pruned to the window and capped at `MAX_REMEMBERED`.
    reloads: VecDeque<(Instant, Duration)>,
    load_time: Duration,
}

impl ThrashMonitor {
    /// Remember a first load, which only sets the scale.
    pub(super) fn record_load(&mut self, took: Duration) {
        self.load_time = took;
    }

    /// Remember a reload that ended at `now` and decide whether the pool is
    /// thrashing on this content.
    /// The most recent measured load time.
    pub(super) fn load_time(&self) -> Duration {
        self.load_time
    }

    pub(super) fn record_reload(&mut self, now: Instant, took: Duration) -> Option<Thrash> {
        self.load_time = took;
        let window = ThrashPolicy::window(took);
        if let Some(start) = now.checked_sub(window) {
            while self.reloads.front().is_some_and(|&(end, _)| end < start) {
                self.reloads.pop_front();
            }
        }
        if self.reloads.len() == ThrashPolicy::MAX_REMEMBERED {
            self.reloads.pop_front();
        }
        self.reloads.push_back((now, took));
        let spent = self.reloads.iter().map(|&(_, took)| took).sum();
        let thrashing = self.reloads.len() >= ThrashPolicy::MIN_RELOADS
            && ThrashPolicy::exceeds_share(spent, window);
        thrashing.then(|| Thrash {
            reloads: u32::try_from(self.reloads.len()).unwrap_or(u32::MAX),
            window,
            load_time: took,
        })
    }
}

/// What the monitor saw when it detected thrashing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Thrash {
    reloads: u32,
    window: Duration,
    load_time: Duration,
}

/// The pool's memory when thrashing was detected.
#[derive(Debug, Clone, Copy)]
pub(super) struct MemoryAtDetection {
    pub(super) budget: MemoryBudget,
    /// The thrashing ontology's measured size, once a read reached its end.
    pub(super) size: Option<ApproxBytes>,
    pub(super) resident: ApproxBytes,
    pub(super) declarations: ApproxBytes,
}

impl Thrash {
    /// The typed error, naming the ontology, the reloads, the window and
    /// the memory. Under [`FaultResponse::Panic`] this panics instead, with
    /// the same message, so a test can never mask a thrash.
    pub(super) fn raise<E, C: std::fmt::Debug>(
        self,
        ontology: &OntologyId,
        content: C,
        memory: MemoryAtDetection,
        response: FaultResponse,
    ) -> RegistryError<E, C> {
        let report = ThrashReport::new(self.reloads, self.window, self.load_time, memory.budget)
            .with_size(memory.size)
            .with_resident(memory.resident)
            .with_declarations(memory.declarations);
        if response.panics() {
            panic!("thrashing on {ontology} ({content:?}): {report}");
        }
        RegistryError::Thrashing {
            ontology: Box::new(ontology.clone()),
            content,
            report: Box::new(report),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{ThrashMonitor, ThrashPolicy};

    fn replay(load: Duration, gap: Duration, reloads: u32) -> bool {
        let mut monitor = ThrashMonitor::default();
        monitor.record_load(load);
        let mut now = Instant::now();
        (0..reloads).any(|_| {
            now += gap + load;
            monitor.record_reload(now, load).is_some()
        })
    }

    #[test]
    fn a_thousand_reloads_within_five_seconds_is_thrashing() {
        let load = Duration::from_millis(5);
        assert!(replay(load, Duration::ZERO, 1000));
    }

    #[test]
    fn slow_ontology_reloaded_back_to_back_is_thrashing() {
        assert!(replay(Duration::from_secs(40), Duration::ZERO, 10));
    }

    #[test]
    fn one_reload_per_ontology_never_thrashes() {
        assert!(!replay(Duration::from_secs(40), Duration::ZERO, 1));
        assert!(!replay(Duration::from_millis(2), Duration::ZERO, 3));
    }

    #[test]
    fn occasional_reloads_below_the_share_do_not_thrash() {
        let load = Duration::from_millis(5);
        assert!(!replay(load, load * 20, 10_000));
    }

    #[test]
    fn window_scales_with_load_time() {
        assert_eq!(
            ThrashPolicy::window(Duration::from_millis(2)),
            ThrashPolicy::MIN_WINDOW
        );
        assert_eq!(
            ThrashPolicy::window(Duration::from_secs(40)),
            Duration::from_secs(2000)
        );
    }

    #[test]
    #[should_panic(expected = "thrashing on")]
    fn the_panic_response_panics_on_thrash() {
        let _ = raise(super::FaultResponse::Panic);
    }

    #[test]
    fn the_report_response_returns_the_typed_error() {
        let error = raise(super::FaultResponse::Report);
        assert!(matches!(
            error,
            owl_structural_model::RegistryError::Thrashing { .. }
        ));
    }

    type Raised =
        owl_structural_model::RegistryError<std::convert::Infallible, crate::DocumentDigest>;

    fn raise(response: super::FaultResponse) -> Raised {
        let mut monitor = ThrashMonitor::default();
        let now = Instant::now();
        let report = (1..=8)
            .find_map(|step| {
                monitor.record_reload(now + Duration::from_millis(step), Duration::from_secs(1))
            })
            .expect("thrash");
        let memory = super::MemoryAtDetection {
            budget: owl_structural_model::MemoryBudget::mebibytes(4),
            size: None,
            resident: owl_structural_model::ApproxBytes::ZERO,
            declarations: owl_structural_model::ApproxBytes::ZERO,
        };
        report.raise(
            &owl_structural_model::OntologyId::anonymous(),
            crate::DocumentDigest::from_bytes([0; 32]),
            memory,
            response,
        )
    }
}
