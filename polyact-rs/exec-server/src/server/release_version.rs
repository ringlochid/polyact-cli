// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Include the startup-cached package release version in executor metadata.

use polyact_build_info::BuildInfo;

use crate::protocol::EnvironmentInfo;

pub(super) fn local_environment_info() -> EnvironmentInfo {
    EnvironmentInfo {
        executor_version: BuildInfo::get().version().to_string(),
        ..EnvironmentInfo::local()
    }
}
