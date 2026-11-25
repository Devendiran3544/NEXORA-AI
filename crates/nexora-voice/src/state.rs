use crate::error::{VoiceError, VoiceResult};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};
use tracing::{info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioState {
    Idle,
    DeviceInitializing,
    Listening,
    SpeechDetected,
    Stopping,
    Error,
}

impl AudioState {
    fn to_u8(self) -> u8 {
        match self {
            AudioState::Idle => 0,
            AudioState::DeviceInitializing => 1,
            AudioState::Listening => 2,
            AudioState::SpeechDetected => 3,
            AudioState::Stopping => 4,
            AudioState::Error => 5,
        }
    }

    fn from_u8(val: u8) -> Self {
        match val {
            0 => AudioState::Idle,
            1 => AudioState::DeviceInitializing,
            2 => AudioState::Listening,
            3 => AudioState::SpeechDetected,
            4 => AudioState::Stopping,
            _ => AudioState::Error,
        }
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            AudioState::DeviceInitializing | AudioState::Listening | AudioState::SpeechDetected
        )
    }

    pub fn can_transition_to(self, target: AudioState) -> bool {
        match (self, target) {
            // Normal startup flow
            (AudioState::Idle, AudioState::DeviceInitializing) => true,
            (AudioState::DeviceInitializing, AudioState::Listening) => true,

            // Active speech transitions
            (AudioState::Listening, AudioState::SpeechDetected) => true,
            (AudioState::SpeechDetected, AudioState::Listening) => true,

            // Normal shutdown transitions
            (AudioState::Listening, AudioState::Stopping) => true,
            (AudioState::SpeechDetected, AudioState::Stopping) => true,
            (AudioState::DeviceInitializing, AudioState::Stopping) => true,
            (AudioState::Stopping, AudioState::Idle) => true,

            // Direct stop from idle is idempotent no-op or valid
            (AudioState::Idle, AudioState::Idle) => true,
            (AudioState::Listening, AudioState::Idle) => true,

            // Error transitions from any state
            (_, AudioState::Error) => true,

            // Recovery from error back to idle
            (AudioState::Error, AudioState::Stopping) => true,
            (AudioState::Error, AudioState::Idle) => true,
            (AudioState::Error, AudioState::DeviceInitializing) => true,

            // Disallow all other transitions
            _ => false,
        }
    }
}

pub struct AudioStateMachine {
    state: AtomicU8,
}

impl AudioStateMachine {
    pub fn new() -> Self {
        Self {
            state: AtomicU8::new(AudioState::Idle.to_u8()),
        }
    }

    pub fn current(&self) -> AudioState {
        AudioState::from_u8(self.state.load(Ordering::SeqCst))
    }

    pub fn transition(&self, target: AudioState) -> VoiceResult<()> {
        let current = self.current();
        if current == target {
            return Ok(());
        }

        if !current.can_transition_to(target) {
            warn!(
                "Invalid audio state transition rejected: {:?} -> {:?}",
                current, target
            );
            return Err(VoiceError::InvalidStateTransition {
                from: current,
                to: target,
            });
        }

        self.state.store(target.to_u8(), Ordering::SeqCst);
        info!("Audio state transition: {:?} -> {:?}", current, target);
        Ok(())
    }

    pub fn force_state(&self, target: AudioState) {
        let prev = self.current();
        self.state.store(target.to_u8(), Ordering::SeqCst);
        warn!("Audio state forcefully set: {:?} -> {:?}", prev, target);
    }
}

impl Default for AudioStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_lifecycle_transitions() {
        let sm = AudioStateMachine::new();
        assert_eq!(sm.current(), AudioState::Idle);

        assert!(sm.transition(AudioState::DeviceInitializing).is_ok());
        assert_eq!(sm.current(), AudioState::DeviceInitializing);

        assert!(sm.transition(AudioState::Listening).is_ok());
        assert_eq!(sm.current(), AudioState::Listening);

        assert!(sm.transition(AudioState::SpeechDetected).is_ok());
        assert_eq!(sm.current(), AudioState::SpeechDetected);

        assert!(sm.transition(AudioState::Listening).is_ok());
        assert_eq!(sm.current(), AudioState::Listening);

        assert!(sm.transition(AudioState::Stopping).is_ok());
        assert_eq!(sm.current(), AudioState::Stopping);

        assert!(sm.transition(AudioState::Idle).is_ok());
        assert_eq!(sm.current(), AudioState::Idle);
    }

    #[test]
    fn test_invalid_transitions_rejected() {
        let sm = AudioStateMachine::new();
        assert_eq!(sm.current(), AudioState::Idle);

        // Cannot jump directly from Idle to SpeechDetected
        let res = sm.transition(AudioState::SpeechDetected);
        assert!(res.is_err());
        assert_eq!(
            res.unwrap_err(),
            VoiceError::InvalidStateTransition {
                from: AudioState::Idle,
                to: AudioState::SpeechDetected,
            }
        );
        assert_eq!(sm.current(), AudioState::Idle);
    }

    #[test]
    fn test_error_transition_and_recovery() {
        let sm = AudioStateMachine::new();
        sm.transition(AudioState::DeviceInitializing).unwrap();

        // Error can happen from any state
        assert!(sm.transition(AudioState::Error).is_ok());
        assert_eq!(sm.current(), AudioState::Error);

        // Can recover from Error back to Idle
        assert!(sm.transition(AudioState::Idle).is_ok());
        assert_eq!(sm.current(), AudioState::Idle);
    }
}
