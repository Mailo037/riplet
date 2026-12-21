use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Idle,
    Starting,
    Recording,
    FinalizingAsr,
    Refining,
    Inserting,
    Completed,
    Cancelled,
    Error,
}

impl Default for Phase {
    fn default() -> Self {
        Self::Idle
    }
}

impl Phase {
    pub fn can_transition(self, next: Self) -> bool {
        use Phase::*;
        match (self, next) {
            (Idle, Starting)
            | (Starting, Recording)
            | (Starting, FinalizingAsr)
            | (Recording, FinalizingAsr)
            | (FinalizingAsr, Refining | Inserting | Completed)
            | (Refining, Inserting | Completed)
            | (Inserting, Completed)
            | (Completed | Cancelled | Error, Idle) => true,
            (Starting | Recording | FinalizingAsr | Refining | Inserting, Cancelled | Error) => {
                true
            }
            _ => false,
        }
    }

    pub fn transition(&mut self, next: Self) -> Result<(), String> {
        if !self.can_transition(next) {
            return Err(format!(
                "Invalid dictation phase transition: {self:?} -> {next:?}"
            ));
        }
        *self = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Phase;

    #[test]
    fn full_pipeline_and_optional_refinement() {
        let mut phase = Phase::default();
        for next in [
            Phase::Starting,
            Phase::Recording,
            Phase::FinalizingAsr,
            Phase::Refining,
            Phase::Inserting,
            Phase::Completed,
            Phase::Idle,
        ] {
            phase.transition(next).unwrap();
        }
        phase.transition(Phase::Starting).unwrap();
        phase.transition(Phase::Recording).unwrap();
        phase.transition(Phase::FinalizingAsr).unwrap();
        phase.transition(Phase::Inserting).unwrap();
        phase.transition(Phase::Completed).unwrap();
    }

    #[test]
    fn fast_previews_finish_without_text_model_or_insertion() {
        let mut phase = Phase::Starting;
        phase.transition(Phase::FinalizingAsr).unwrap();
        phase.transition(Phase::Completed).unwrap();
    }

    #[test]
    fn cancellation_errors_and_invalid_jumps() {
        for active in [
            Phase::Starting,
            Phase::Recording,
            Phase::FinalizingAsr,
            Phase::Refining,
            Phase::Inserting,
        ] {
            assert!(active.can_transition(Phase::Cancelled));
            assert!(active.can_transition(Phase::Error));
        }
        let mut phase = Phase::Idle;
        assert!(phase.transition(Phase::Completed).is_err());
        assert_eq!(phase, Phase::Idle);
        phase.transition(Phase::Starting).unwrap();
        phase.transition(Phase::Cancelled).unwrap();
        assert!(!phase.can_transition(Phase::Recording));
        phase.transition(Phase::Idle).unwrap();
        phase.transition(Phase::Starting).unwrap();
        phase.transition(Phase::Error).unwrap();
        assert!(phase.can_transition(Phase::Idle));
    }
}
