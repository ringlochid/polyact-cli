// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Seatbelt keeps deny globs as native patterns; no snapshot scan is needed.

use super::dependencies::Dependency;
use super::dependencies::IntegrityCommand;
use super::dependencies::polyact_executable;
use polyact_protocol::permissions::FileSystemSandboxPolicy;
use polyact_sandboxing::SandboxType;
use polyact_utils_absolute_path::AbsolutePathBuf;
use std::io;
use std::path::PathBuf;

pub(super) const SANDBOX_TYPE: SandboxType = SandboxType::MacosSeatbelt;
pub(super) const NAME: &str = "seatbelt";

pub(super) fn critical_dependencies(
    _request: &IntegrityCommand,
    _policy: &FileSystemSandboxPolicy,
    _cwd: &AbsolutePathBuf,
) -> io::Result<Vec<Dependency>> {
    Ok(vec![
        polyact_executable(),
        (
            "seatbelt",
            Ok(PathBuf::from(
                polyact_sandboxing::seatbelt::MACOS_PATH_TO_SEATBELT_EXECUTABLE,
            )),
        ),
    ])
}

pub(super) fn prepare_policy(
    _request: &IntegrityCommand,
    policy: FileSystemSandboxPolicy,
    _cwd: &AbsolutePathBuf,
) -> io::Result<FileSystemSandboxPolicy> {
    Ok(policy)
}
