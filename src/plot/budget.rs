//! Deterministic resource limits shared by all sampled plots in one frame.
pub(crate) const CURVE_EVALUATIONS: usize = 32_768;
pub(crate) const FRAME_EVALUATIONS: usize = 200_000;
pub(super) const CURVE_WORK: usize = 1_000_000;
pub(super) const FRAME_WORK: usize = 4_000_000;
pub(crate) struct SampleBudget {
    pub(super) remaining: usize,
    pub(super) work_remaining: usize,
}

impl SampleBudget {
    pub(crate) fn new() -> Self {
        Self {
            remaining: FRAME_EVALUATIONS,
            work_remaining: FRAME_WORK,
        }
    }

    // Reserve the same budget on cache hits so incremental and cold builds
    // have the same deterministic resource limit and output completeness.
    pub(crate) fn reserve(&mut self, evaluations: usize, work: usize) -> bool {
        if evaluations > self.remaining || work > self.work_remaining {
            return false;
        }
        self.remaining -= evaluations;
        self.work_remaining -= work;
        true
    }
}
