// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Capture, prepare credential-safe state, and render restorable shell snapshots.

#[path = "shell_snapshot_capture.rs"]
mod capture;
#[path = "shell_snapshot_credentials.rs"]
mod credentials;
#[path = "shell_snapshot_exports.rs"]
mod exports;
#[path = "shell_snapshot_literals.rs"]
mod literals;
#[path = "shell_snapshot_render.rs"]
mod render;
#[path = "shell_snapshot_restore.rs"]
mod restore;

pub use capture::CapturedSnapshot;
pub use capture::CapturedStartupEnvironment;
pub use capture::SnapshotCaptureOptions;
pub use capture::snapshot_capture_script;
pub use capture::snapshot_source_capture_script;
pub use credentials::PreparedSnapshot;
pub use credentials::SnapshotCredentialEnvironment;
pub use credentials::prepare_snapshot_credentials;
pub use restore::SNAPSHOT_BROKERED_UNSET_ENV_PREFIX;
pub use restore::SNAPSHOT_BROKERED_VALUE_ENV_PREFIX;
pub use restore::build_brokered_credential_exports;

use capture::BASH_SH_SNAPSHOT_HEADER;

#[cfg(all(test, unix))]
#[path = "shell_snapshot_tests.rs"]
mod tests;

/// Returns the POSIX shell helper used to resolve supported `ENV` startup paths.
///
/// The helper deliberately supports only non-evaluating path forms. Unsupported
/// shell expressions are returned unchanged rather than executed.
pub fn posix_env_path_expansion_function() -> &'static str {
    r#"__polyact_snapshot_expand_env() (
  set +u
  __polyact_snapshot_getenv() {
    # Preserve the value separately from lookup status and its formatting newline.
    __polyact_env_expanded=$(
      if command -v printenv >/dev/null 2>&1; then
        printenv "$1"
      elif [ "$1" = PATH ]; then
        [ "${PATH+x}" = x ] && printf '%s\n' "$PATH"
      else
        command -p printenv "$1"
      fi && printf '.'
    ) || return 1
    __polyact_env_expanded=${__polyact_env_expanded%?}
    __polyact_env_expanded=${__polyact_env_expanded%?}
  }
  __polyact_env_file=$1
  case "$__polyact_env_file" in
    '~/'*) __polyact_env_file="${HOME-}/${__polyact_env_file#*/}" ;;
    '${PATH%%:*}') __polyact_env_file="${PATH%%:*}" ;;
    '${PATH%%:*}/'*) __polyact_env_file="${PATH%%:*}/${__polyact_env_file#*/}" ;;
    '${'*)
      __polyact_env_body=${__polyact_env_file#\$\{}
      case "$__polyact_env_body" in
        *\}*)
          __polyact_env_name=${__polyact_env_body%%\}*}
          __polyact_env_suffix=${__polyact_env_body#*\}}
          case "$__polyact_env_name" in
            *:-*)
              __polyact_env_default=${__polyact_env_name#*:-}
              __polyact_env_name=${__polyact_env_name%%:-*}
              __polyact_env_has_default=1
              ;;
            *) __polyact_env_has_default= ;;
          esac
          case "$__polyact_env_name" in
            ''|[0-9]*|*[!A-Za-z0-9_]*) ;;
            *)
              case "$__polyact_env_suffix" in
                ''|/*)
                  if __polyact_snapshot_getenv "$__polyact_env_name" 2>/dev/null &&
                    { [ -n "$__polyact_env_expanded" ] || [ -z "$__polyact_env_has_default" ]; }; then
                    __polyact_env_file="$__polyact_env_expanded$__polyact_env_suffix"
                  elif [ -n "$__polyact_env_has_default" ]; then
                    __polyact_env_default=$(__polyact_snapshot_expand_env "$__polyact_env_default")
                    __polyact_env_file="$__polyact_env_default$__polyact_env_suffix"
                  fi
                  ;;
              esac
              ;;
          esac
          ;;
      esac
      ;;
    '$'*)
      __polyact_env_name=${__polyact_env_file%%/*}
      __polyact_env_name=${__polyact_env_name#\$}
      case "$__polyact_env_name" in
        ''|[0-9]*|*[!A-Za-z0-9_]*) ;;
        *)
          if __polyact_snapshot_getenv "$__polyact_env_name" 2>/dev/null; then
            if [ "$__polyact_env_file" = "\$$__polyact_env_name" ]; then
              __polyact_env_file=$__polyact_env_expanded
            else
              __polyact_env_file="$__polyact_env_expanded/${__polyact_env_file#*/}"
            fi
          fi
          ;;
      esac
      ;;
  esac
  printf '%s' "$__polyact_env_file"
)"#
}

#[derive(Clone, Copy)]
pub enum SnapshotStartup {
    Interactive,
    NonInteractive,
}
