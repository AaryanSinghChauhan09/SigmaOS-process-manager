//! SigmaOS Process Manager
//!
//! Process lifecycle supervision with restart policies and health tracking.
//! Each `ProcessSpec` declares how a process should be managed: its restart
//! policy, max restarts, and expected exit codes.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

/// Restart policy for a supervised process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RestartPolicy {
    /// Never restart — run once.
    Never,
    /// Always restart on any exit.
    Always,
    /// Restart only on non-zero exit.
    OnFailure,
}

/// Lifecycle state of a supervised process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcessState {
    Stopped,
    Running,
    Failed { exit_code: i32 },
    Completed,
}

/// Specification for a supervised process.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessSpec {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub restart_policy: RestartPolicy,
    pub max_restarts: u32,
}

/// Runtime record for a supervised process.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessRecord {
    pub spec: ProcessSpec,
    pub state: ProcessState,
    pub restart_count: u32,
}

#[derive(Debug, Error, PartialEq)]
pub enum PmError {
    #[error("process '{0}' not found")]
    NotFound(String),
    #[error("process '{0}' already registered")]
    Duplicate(String),
    #[error("process name must not be empty")]
    EmptyName,
    #[error("process '{0}' exceeded max restarts ({1})")]
    MaxRestartsExceeded(String, u32),
}

/// The process supervisor.
#[derive(Debug, Default)]
pub struct ProcessManager {
    processes: HashMap<String, ProcessRecord>,
}

impl ProcessManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a new process spec.
    pub fn register(&mut self, spec: ProcessSpec) -> Result<(), PmError> {
        if spec.name.is_empty() {
            return Err(PmError::EmptyName);
        }
        if self.processes.contains_key(&spec.name) {
            return Err(PmError::Duplicate(spec.name.clone()));
        }
        self.processes.insert(
            spec.name.clone(),
            ProcessRecord {
                spec,
                state: ProcessState::Stopped,
                restart_count: 0,
            },
        );
        Ok(())
    }

    /// Mark a process as running.
    pub fn start(&mut self, name: &str) -> Result<(), PmError> {
        let rec = self.get_mut(name)?;
        rec.state = ProcessState::Running;
        Ok(())
    }

    /// Report a process exit. Applies restart policy.
    pub fn report_exit(&mut self, name: &str, exit_code: i32) -> Result<ProcessState, PmError> {
        let rec = self.get_mut(name)?;
        let should_restart = match rec.spec.restart_policy {
            RestartPolicy::Never => false,
            RestartPolicy::Always => true,
            RestartPolicy::OnFailure => exit_code != 0,
        };

        if should_restart {
            if rec.restart_count >= rec.spec.max_restarts {
                rec.state = ProcessState::Failed { exit_code };
                return Err(PmError::MaxRestartsExceeded(
                    name.to_string(),
                    rec.spec.max_restarts,
                ));
            }
            rec.restart_count += 1;
            rec.state = ProcessState::Running;
        } else if exit_code == 0 {
            rec.state = ProcessState::Completed;
        } else {
            rec.state = ProcessState::Failed { exit_code };
        }

        Ok(rec.state.clone())
    }

    pub fn state(&self, name: &str) -> Result<&ProcessState, PmError> {
        self.processes
            .get(name)
            .map(|r| &r.state)
            .ok_or_else(|| PmError::NotFound(name.to_string()))
    }

    pub fn restart_count(&self, name: &str) -> Result<u32, PmError> {
        self.processes
            .get(name)
            .map(|r| r.restart_count)
            .ok_or_else(|| PmError::NotFound(name.to_string()))
    }

    fn get_mut(&mut self, name: &str) -> Result<&mut ProcessRecord, PmError> {
        self.processes
            .get_mut(name)
            .ok_or_else(|| PmError::NotFound(name.to_string()))
    }

    /// All registered process records, ordered by name for deterministic output.
    pub fn records(&self) -> Vec<ProcessRecord> {
        let mut v: Vec<ProcessRecord> = self.processes.values().cloned().collect();
        v.sort_by(|a, b| a.spec.name.cmp(&b.spec.name));
        v
    }

    /// Replace all records (used to restore persisted state).
    pub fn restore(&mut self, records: Vec<ProcessRecord>) {
        self.processes.clear();
        for rec in records {
            self.processes.insert(rec.spec.name.clone(), rec);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(name: &str, policy: RestartPolicy, max: u32) -> ProcessSpec {
        ProcessSpec {
            name: name.to_string(),
            command: "/usr/bin/sigma-svc".to_string(),
            args: vec![],
            restart_policy: policy,
            max_restarts: max,
        }
    }

    // Arrange: OnFailure policy, exit code 1
    // Act: report_exit(1)
    // Assert: restart_count increments, state is Running
    #[test]
    fn test_on_failure_restarts_on_nonzero_exit_aaa() {
        let mut pm = ProcessManager::new();
        pm.register(spec("svc-a", RestartPolicy::OnFailure, 3))
            .unwrap();
        pm.start("svc-a").unwrap();
        let state = pm.report_exit("svc-a", 1).unwrap();
        assert_eq!(state, ProcessState::Running);
        assert_eq!(pm.restart_count("svc-a").unwrap(), 1);
    }

    // Arrange: Never policy, exit code 0
    // Act: report_exit(0)
    // Assert: state is Completed
    #[test]
    fn test_never_policy_exit_zero_completes_aaa() {
        let mut pm = ProcessManager::new();
        pm.register(spec("svc-b", RestartPolicy::Never, 0)).unwrap();
        pm.start("svc-b").unwrap();
        let state = pm.report_exit("svc-b", 0).unwrap();
        assert_eq!(state, ProcessState::Completed);
    }

    // Arrange: OnFailure policy, max_restarts = 1, fail twice
    // Act: report_exit(1) twice
    // Assert: second call returns MaxRestartsExceeded
    #[test]
    fn test_max_restarts_exceeded_returns_error_aaa() {
        let mut pm = ProcessManager::new();
        pm.register(spec("svc-c", RestartPolicy::OnFailure, 1))
            .unwrap();
        pm.start("svc-c").unwrap();
        pm.report_exit("svc-c", 1).unwrap(); // first restart
        let err = pm.report_exit("svc-c", 1).unwrap_err();
        assert!(matches!(err, PmError::MaxRestartsExceeded(_, 1)));
    }

    // Arrange: duplicate registration
    // Act: register twice with same name
    // Assert: Duplicate error
    #[test]
    fn test_duplicate_registration_rejected_aaa() {
        let mut pm = ProcessManager::new();
        pm.register(spec("svc-d", RestartPolicy::Never, 0)).unwrap();
        let err = pm
            .register(spec("svc-d", RestartPolicy::Never, 0))
            .unwrap_err();
        assert_eq!(err, PmError::Duplicate("svc-d".to_string()));
    }

    // Arrange: empty name
    // Act: register with empty name
    // Assert: EmptyName error
    #[test]
    fn test_empty_name_rejected_aaa() {
        let mut pm = ProcessManager::new();
        let err = pm.register(spec("", RestartPolicy::Never, 0)).unwrap_err();
        assert_eq!(err, PmError::EmptyName);
    }

    // Arrange: Always policy, exit 0
    // Act: report_exit(0)
    // Assert: still Running (always restart)
    #[test]
    fn test_always_policy_restarts_on_zero_exit_aaa() {
        let mut pm = ProcessManager::new();
        pm.register(spec("svc-e", RestartPolicy::Always, 10))
            .unwrap();
        pm.start("svc-e").unwrap();
        let state = pm.report_exit("svc-e", 0).unwrap();
        assert_eq!(state, ProcessState::Running);
    }

    // Arrange: manager with registered process, start and report non-zero exit twice
    // Act: restart_count("svc-f")
    // Assert: returns 2
    #[test]
    fn test_restart_count_increments_on_failure_aaa() {
        let mut pm = ProcessManager::new();
        pm.register(spec("svc-f", RestartPolicy::OnFailure, 5))
            .unwrap();
        pm.start("svc-f").unwrap();
        pm.report_exit("svc-f", 1).unwrap();
        pm.report_exit("svc-f", 2).unwrap();
        assert_eq!(pm.restart_count("svc-f").unwrap(), 2);
    }

    // Arrange: empty process manager
    // Act: query state and start unknown process
    // Assert: returns NotFound error
    #[test]
    fn test_unknown_process_returns_not_found_aaa() {
        let mut pm = ProcessManager::new();
        assert!(matches!(pm.state("missing"), Err(PmError::NotFound(_))));
        assert!(matches!(pm.start("missing"), Err(PmError::NotFound(_))));
    }
}
