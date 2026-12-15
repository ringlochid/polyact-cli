// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use crate::bespoke_event_handling::apply_bespoke_event_handling;
use crate::command_exec::CommandExecManager;
use crate::command_exec::StartCommandExecParams;
use crate::config_manager::ConfigManager;
use crate::error_code::INPUT_TOO_LARGE_ERROR_CODE;
use crate::error_code::invalid_params;
use crate::models::supported_models;
use crate::outgoing_message::ConnectionId;
use crate::outgoing_message::ConnectionRequestId;
use crate::outgoing_message::OutgoingMessageSender;
use crate::outgoing_message::RequestContext;
use crate::outgoing_message::ThreadScopedOutgoingMessageSender;
use crate::skills_watcher::SkillsWatcher;
use crate::thread_status::ThreadWatchManager;
use crate::thread_status::resolve_thread_status;
use chrono::Duration as ChronoDuration;
use chrono::SecondsFormat;
use polyact_analytics::AnalyticsEventsClient;
use polyact_analytics::AnalyticsJsonRpcError;
use polyact_analytics::InputError;
use polyact_analytics::TurnSteerRequestError;
use polyact_app_server_protocol::Account;
use polyact_app_server_protocol::AccountLoginCompletedNotification;
use polyact_app_server_protocol::AccountTokenUsageDailyBucket;
use polyact_app_server_protocol::AccountTokenUsageSummary;
use polyact_app_server_protocol::AccountUpdatedNotification;
use polyact_app_server_protocol::AddCreditsNudgeCreditType;
use polyact_app_server_protocol::AddCreditsNudgeEmailStatus;
use polyact_app_server_protocol::AdditionalContextEntry;
use polyact_app_server_protocol::AdditionalContextKind;
use polyact_app_server_protocol::AppListUpdatedNotification;
use polyact_app_server_protocol::AppSummary;
use polyact_app_server_protocol::AppTemplateSummary;
use polyact_app_server_protocol::AppTemplateUnavailableReason;
use polyact_app_server_protocol::AppsInstalledParams;
use polyact_app_server_protocol::AppsInstalledResponse;
use polyact_app_server_protocol::AppsListParams;
use polyact_app_server_protocol::AppsListResponse;
use polyact_app_server_protocol::AppsReadParams;
use polyact_app_server_protocol::AppsReadResponse;
use polyact_app_server_protocol::AskForApproval;
use polyact_app_server_protocol::AuthMode;
use polyact_app_server_protocol::CancelLoginAccountParams;
use polyact_app_server_protocol::CancelLoginAccountResponse;
use polyact_app_server_protocol::CancelLoginAccountStatus;
use polyact_app_server_protocol::ClientInfo;
use polyact_app_server_protocol::ClientRequest;
use polyact_app_server_protocol::ClientResponsePayload;
use polyact_app_server_protocol::PolyActErrorInfo;
use polyact_app_server_protocol::CollaborationModeListParams;
use polyact_app_server_protocol::CollaborationModeListResponse;
use polyact_app_server_protocol::CommandExecParams;
use polyact_app_server_protocol::CommandExecResizeParams;
use polyact_app_server_protocol::CommandExecTerminateParams;
use polyact_app_server_protocol::CommandExecWriteParams;
use polyact_app_server_protocol::ConfigWarningNotification;
use polyact_app_server_protocol::ConsumeAccountRateLimitResetCreditOutcome;
use polyact_app_server_protocol::ConsumeAccountRateLimitResetCreditParams;
use polyact_app_server_protocol::ConsumeAccountRateLimitResetCreditResponse;
use polyact_app_server_protocol::ConversationGitInfo;
use polyact_app_server_protocol::ConversationSummary;
use polyact_app_server_protocol::DeprecationNoticeNotification;
use polyact_app_server_protocol::DynamicToolFunctionSpec;
use polyact_app_server_protocol::DynamicToolNamespaceTool;
use polyact_app_server_protocol::DynamicToolSpec;
use polyact_app_server_protocol::EnvironmentAddParams;
use polyact_app_server_protocol::EnvironmentAddResponse;
use polyact_app_server_protocol::EnvironmentInfoParams;
use polyact_app_server_protocol::EnvironmentInfoResponse;
use polyact_app_server_protocol::EnvironmentShellInfo;
use polyact_app_server_protocol::EnvironmentStatusKind;
use polyact_app_server_protocol::EnvironmentStatusParams;
use polyact_app_server_protocol::EnvironmentStatusResponse;
use polyact_app_server_protocol::ExperimentalFeature as ApiExperimentalFeature;
use polyact_app_server_protocol::ExperimentalFeatureListParams;
use polyact_app_server_protocol::ExperimentalFeatureListResponse;
use polyact_app_server_protocol::ExperimentalFeatureStage as ApiExperimentalFeatureStage;
use polyact_app_server_protocol::FeedbackUploadParams;
use polyact_app_server_protocol::FeedbackUploadResponse;
use polyact_app_server_protocol::GetAccountParams;
use polyact_app_server_protocol::GetAccountRateLimitsResponse;
use polyact_app_server_protocol::GetAccountResponse;
use polyact_app_server_protocol::GetAccountTokenUsageParams;
use polyact_app_server_protocol::GetAccountTokenUsageResponse;
use polyact_app_server_protocol::GetAuthStatusParams;
use polyact_app_server_protocol::GetAuthStatusResponse;
use polyact_app_server_protocol::GetConversationSummaryParams;
use polyact_app_server_protocol::GetConversationSummaryResponse;
use polyact_app_server_protocol::GetWorkspaceMessagesResponse;
use polyact_app_server_protocol::GitDiffToRemoteParams;
use polyact_app_server_protocol::GitDiffToRemoteResponse;
use polyact_app_server_protocol::GitInfo as ApiGitInfo;
use polyact_app_server_protocol::HookHandlerMetadata;
use polyact_app_server_protocol::HookMetadata;
use polyact_app_server_protocol::HooksListParams;
use polyact_app_server_protocol::HooksListResponse;
use polyact_app_server_protocol::InitializeParams;
use polyact_app_server_protocol::InitializeResponse;
use polyact_app_server_protocol::InstalledApp;
use polyact_app_server_protocol::JSONRPCErrorError;
use polyact_app_server_protocol::ListMcpServerStatusParams;
use polyact_app_server_protocol::ListMcpServerStatusResponse;
use polyact_app_server_protocol::LoginAccountParams;
use polyact_app_server_protocol::LoginAccountResponse;
use polyact_app_server_protocol::LoginApiKeyParams;
use polyact_app_server_protocol::LoginAppBrand;
use polyact_app_server_protocol::LogoutAccountResponse;
use polyact_app_server_protocol::MarketplaceAddParams;
use polyact_app_server_protocol::MarketplaceAddResponse;
use polyact_app_server_protocol::MarketplaceInterface;
use polyact_app_server_protocol::MarketplaceRemoveParams;
use polyact_app_server_protocol::MarketplaceRemoveResponse;
use polyact_app_server_protocol::MarketplaceUpgradeErrorInfo;
use polyact_app_server_protocol::MarketplaceUpgradeParams;
use polyact_app_server_protocol::MarketplaceUpgradeResponse;
use polyact_app_server_protocol::McpResourceReadParams;
use polyact_app_server_protocol::McpResourceReadResponse;
use polyact_app_server_protocol::McpServerOauthClientRegistration;
use polyact_app_server_protocol::McpServerOauthLoginCompletedNotification;
use polyact_app_server_protocol::McpServerOauthLoginParams;
use polyact_app_server_protocol::McpServerOauthLoginResponse;
use polyact_app_server_protocol::McpServerRefreshResponse;
use polyact_app_server_protocol::McpServerStatus;
use polyact_app_server_protocol::McpServerStatusDetail;
use polyact_app_server_protocol::McpServerToolCallParams;
use polyact_app_server_protocol::McpServerToolCallResponse;
use polyact_app_server_protocol::MemoryResetResponse;
use polyact_app_server_protocol::MockExperimentalMethodParams;
use polyact_app_server_protocol::MockExperimentalMethodResponse;
use polyact_app_server_protocol::ModelListParams;
use polyact_app_server_protocol::ModelListResponse;
use polyact_app_server_protocol::PermissionProfileListParams;
use polyact_app_server_protocol::PermissionProfileListResponse;
use polyact_app_server_protocol::PermissionProfileSummary;
use polyact_app_server_protocol::PluginDetail;
use polyact_app_server_protocol::PluginInstallParams;
use polyact_app_server_protocol::PluginInstallResponse;
use polyact_app_server_protocol::PluginInstalledParams;
use polyact_app_server_protocol::PluginInstalledResponse;
use polyact_app_server_protocol::PluginInterface;
use polyact_app_server_protocol::PluginListMarketplaceKind;
use polyact_app_server_protocol::PluginListParams;
use polyact_app_server_protocol::PluginListResponse;
use polyact_app_server_protocol::PluginMarketplaceEntry;
use polyact_app_server_protocol::PluginReadParams;
use polyact_app_server_protocol::PluginReadResponse;
use polyact_app_server_protocol::PluginShareCheckoutParams;
use polyact_app_server_protocol::PluginShareCheckoutResponse;
use polyact_app_server_protocol::PluginShareContext;
use polyact_app_server_protocol::PluginShareDeleteParams;
use polyact_app_server_protocol::PluginShareDeleteResponse;
use polyact_app_server_protocol::PluginShareDiscoverability;
use polyact_app_server_protocol::PluginShareListItem;
use polyact_app_server_protocol::PluginShareListParams;
use polyact_app_server_protocol::PluginShareListResponse;
use polyact_app_server_protocol::PluginSharePrincipal;
use polyact_app_server_protocol::PluginSharePrincipalType;
use polyact_app_server_protocol::PluginShareSaveParams;
use polyact_app_server_protocol::PluginShareSaveResponse;
use polyact_app_server_protocol::PluginShareTarget;
use polyact_app_server_protocol::PluginShareUpdateDiscoverability;
use polyact_app_server_protocol::PluginShareUpdateTargetsParams;
use polyact_app_server_protocol::PluginShareUpdateTargetsResponse;
use polyact_app_server_protocol::PluginSkillReadParams;
use polyact_app_server_protocol::PluginSkillReadResponse;
use polyact_app_server_protocol::PluginSource;
use polyact_app_server_protocol::PluginSummary;
use polyact_app_server_protocol::PluginUninstallParams;
use polyact_app_server_protocol::PluginUninstallResponse;
use polyact_app_server_protocol::RateLimitResetCredit;
use polyact_app_server_protocol::RateLimitResetCreditStatus;
use polyact_app_server_protocol::RateLimitResetCreditsSummary;
use polyact_app_server_protocol::RateLimitResetType;
use polyact_app_server_protocol::RequestId;
use polyact_app_server_protocol::ReviewStartParams;
use polyact_app_server_protocol::ReviewStartResponse;
use polyact_app_server_protocol::ReviewTarget as ApiReviewTarget;
use polyact_app_server_protocol::SandboxMode;
use polyact_app_server_protocol::SendAddCreditsNudgeEmailParams;
use polyact_app_server_protocol::SendAddCreditsNudgeEmailResponse;
use polyact_app_server_protocol::ServerNotification;
use polyact_app_server_protocol::SkillSummary;
use polyact_app_server_protocol::SkillsConfigWriteParams;
use polyact_app_server_protocol::SkillsConfigWriteResponse;
use polyact_app_server_protocol::SkillsExtraRootsSetParams;
use polyact_app_server_protocol::SkillsExtraRootsSetResponse;
use polyact_app_server_protocol::SkillsListParams;
use polyact_app_server_protocol::SkillsListResponse;
use polyact_app_server_protocol::SortDirection;
use polyact_app_server_protocol::Thread;
use polyact_app_server_protocol::ThreadApproveGuardianDeniedActionParams;
use polyact_app_server_protocol::ThreadApproveGuardianDeniedActionResponse;
use polyact_app_server_protocol::ThreadArchiveParams;
use polyact_app_server_protocol::ThreadArchiveResponse;
use polyact_app_server_protocol::ThreadArchivedNotification;
use polyact_app_server_protocol::ThreadBackgroundTerminal;
use polyact_app_server_protocol::ThreadBackgroundTerminalsCleanParams;
use polyact_app_server_protocol::ThreadBackgroundTerminalsCleanResponse;
use polyact_app_server_protocol::ThreadBackgroundTerminalsListParams;
use polyact_app_server_protocol::ThreadBackgroundTerminalsListResponse;
use polyact_app_server_protocol::ThreadBackgroundTerminalsTerminateParams;
use polyact_app_server_protocol::ThreadBackgroundTerminalsTerminateResponse;
use polyact_app_server_protocol::ThreadClosedNotification;
use polyact_app_server_protocol::ThreadCompactStartParams;
use polyact_app_server_protocol::ThreadCompactStartResponse;
use polyact_app_server_protocol::ThreadDecrementElicitationParams;
use polyact_app_server_protocol::ThreadDecrementElicitationResponse;
use polyact_app_server_protocol::ThreadDeleteParams;
use polyact_app_server_protocol::ThreadDeleteResponse;
use polyact_app_server_protocol::ThreadDeletedNotification;
use polyact_app_server_protocol::ThreadEnvironment;
use polyact_app_server_protocol::ThreadForkParams;
use polyact_app_server_protocol::ThreadForkResponse;
use polyact_app_server_protocol::ThreadGoal;
use polyact_app_server_protocol::ThreadGoalClearParams;
use polyact_app_server_protocol::ThreadGoalClearResponse;
use polyact_app_server_protocol::ThreadGoalClearedNotification;
use polyact_app_server_protocol::ThreadGoalGetParams;
use polyact_app_server_protocol::ThreadGoalGetResponse;
use polyact_app_server_protocol::ThreadGoalSetParams;
use polyact_app_server_protocol::ThreadGoalSetResponse;
use polyact_app_server_protocol::ThreadGoalStatus;
use polyact_app_server_protocol::ThreadGoalUpdatedNotification;
use polyact_app_server_protocol::ThreadHistoryBuilder;
use polyact_app_server_protocol::ThreadIncrementElicitationParams;
use polyact_app_server_protocol::ThreadIncrementElicitationResponse;
use polyact_app_server_protocol::ThreadInjectItemsParams;
use polyact_app_server_protocol::ThreadInjectItemsResponse;
use polyact_app_server_protocol::ThreadItemEntry;
use polyact_app_server_protocol::ThreadItemPayload;
use polyact_app_server_protocol::ThreadItemsListParams;
use polyact_app_server_protocol::ThreadItemsListResponse;
use polyact_app_server_protocol::ThreadItemsReadParams;
use polyact_app_server_protocol::ThreadItemsReadResponse;
use polyact_app_server_protocol::ThreadListCwdFilter;
use polyact_app_server_protocol::ThreadListParams;
use polyact_app_server_protocol::ThreadListResponse;
use polyact_app_server_protocol::ThreadLoadedListParams;
use polyact_app_server_protocol::ThreadLoadedListResponse;
use polyact_app_server_protocol::ThreadMemoryModeSetParams;
use polyact_app_server_protocol::ThreadMemoryModeSetResponse;
use polyact_app_server_protocol::ThreadMetadataGitInfoUpdateParams;
use polyact_app_server_protocol::ThreadMetadataUpdateParams;
use polyact_app_server_protocol::ThreadMetadataUpdateResponse;
use polyact_app_server_protocol::ThreadNameUpdatedNotification;
use polyact_app_server_protocol::ThreadProjectUpdatedNotification;
use polyact_app_server_protocol::ThreadReadParams;
use polyact_app_server_protocol::ThreadReadResponse;
use polyact_app_server_protocol::ThreadRealtimeAppendAudioParams;
use polyact_app_server_protocol::ThreadRealtimeAppendAudioResponse;
use polyact_app_server_protocol::ThreadRealtimeAppendSpeechParams;
use polyact_app_server_protocol::ThreadRealtimeAppendSpeechResponse;
use polyact_app_server_protocol::ThreadRealtimeAppendTextParams;
use polyact_app_server_protocol::ThreadRealtimeAppendTextResponse;
use polyact_app_server_protocol::ThreadRealtimeListVoicesResponse;
use polyact_app_server_protocol::ThreadRealtimeStartParams;
use polyact_app_server_protocol::ThreadRealtimeStartResponse;
use polyact_app_server_protocol::ThreadRealtimeStartTransport;
use polyact_app_server_protocol::ThreadRealtimeStopParams;
use polyact_app_server_protocol::ThreadRealtimeStopResponse;
use polyact_app_server_protocol::ThreadResumeInitialTurnsPageParams;
use polyact_app_server_protocol::ThreadResumeParams;
use polyact_app_server_protocol::ThreadResumeResponse;
use polyact_app_server_protocol::ThreadSearchOccurrence;
use polyact_app_server_protocol::ThreadSearchOccurrencesParams;
use polyact_app_server_protocol::ThreadSearchOccurrencesResponse;
use polyact_app_server_protocol::ThreadSearchParams;
use polyact_app_server_protocol::ThreadSearchResponse;
use polyact_app_server_protocol::ThreadSearchResult;
use polyact_app_server_protocol::ThreadSearchSortKey;
use polyact_app_server_protocol::ThreadSearchTextRange;
use polyact_app_server_protocol::ThreadSetNameParams;
use polyact_app_server_protocol::ThreadSetNameResponse;
use polyact_app_server_protocol::ThreadSettings;
use polyact_app_server_protocol::ThreadSettingsUpdateParams;
use polyact_app_server_protocol::ThreadSettingsUpdateResponse;
use polyact_app_server_protocol::ThreadShellCommandParams;
use polyact_app_server_protocol::ThreadShellCommandResponse;
use polyact_app_server_protocol::ThreadSortKey;
use polyact_app_server_protocol::ThreadSourceKind;
use polyact_app_server_protocol::ThreadStartParams;
use polyact_app_server_protocol::ThreadStartResponse;
use polyact_app_server_protocol::ThreadStartedNotification;
use polyact_app_server_protocol::ThreadStatus;
use polyact_app_server_protocol::ThreadTimelineListParams;
use polyact_app_server_protocol::ThreadTimelineListResponse;
use polyact_app_server_protocol::ThreadTurnsListParams;
use polyact_app_server_protocol::ThreadTurnsListResponse;
use polyact_app_server_protocol::ThreadUnarchiveParams;
use polyact_app_server_protocol::ThreadUnarchiveResponse;
use polyact_app_server_protocol::ThreadUnarchivedNotification;
use polyact_app_server_protocol::ThreadUnsubscribeParams;
use polyact_app_server_protocol::ThreadUnsubscribeResponse;
use polyact_app_server_protocol::ThreadUnsubscribeStatus;
use polyact_app_server_protocol::Turn;
use polyact_app_server_protocol::TurnEnvironmentParams;
use polyact_app_server_protocol::TurnError;
use polyact_app_server_protocol::TurnInterruptParams;
use polyact_app_server_protocol::TurnInterruptResponse;
use polyact_app_server_protocol::TurnItemsView;
use polyact_app_server_protocol::TurnSettingsUpdateParams;
use polyact_app_server_protocol::TurnSettingsUpdateResponse;
use polyact_app_server_protocol::TurnSettingsUpdateStatus;
use polyact_app_server_protocol::TurnStartParams;
use polyact_app_server_protocol::TurnStartResponse;
use polyact_app_server_protocol::TurnStatus;
use polyact_app_server_protocol::TurnSteerParams;
use polyact_app_server_protocol::TurnSteerResponse;
use polyact_app_server_protocol::UserInput as V2UserInput;
use polyact_app_server_protocol::WindowsSandboxReadiness;
use polyact_app_server_protocol::WindowsSandboxReadinessResponse;
use polyact_app_server_protocol::WindowsSandboxSetupCompletedNotification;
use polyact_app_server_protocol::WindowsSandboxSetupMode;
use polyact_app_server_protocol::WindowsSandboxSetupStartParams;
use polyact_app_server_protocol::WindowsSandboxSetupStartResponse;
use polyact_app_server_protocol::WorkspaceMessage;
use polyact_app_server_protocol::WorkspaceMessageType;
use polyact_arg0::Arg0DispatchPaths;
use polyact_backend_client::AddCreditsNudgeCreditType as BackendAddCreditsNudgeCreditType;
use polyact_backend_client::Client as BackendClient;
use polyact_backend_client::PolyActWorkspaceMessage as BackendWorkspaceMessage;
use polyact_backend_client::PolyActWorkspaceMessageType as BackendWorkspaceMessageType;
use polyact_backend_client::PolyActWorkspaceMessagesResponse as BackendWorkspaceMessagesResponse;
use polyact_backend_client::ConsumeRateLimitResetCreditCode as BackendConsumeRateLimitResetCreditCode;
use polyact_backend_client::RateLimitResetCreditDetails as BackendRateLimitResetCreditDetails;
use polyact_backend_client::RateLimitResetCreditsDetails as BackendRateLimitResetCreditsDetails;
use polyact_backend_client::RequestError as BackendRequestError;
use polyact_backend_client::TokenUsageProfile;
use polyact_chatgpt::connectors;
use polyact_config::CloudConfigBundleLoadError;
use polyact_config::CloudConfigBundleLoadErrorCode;
use polyact_config::ConfigLayerStack;
use polyact_config::loader::project_trust_key;
use polyact_config::types::McpServerTransportConfig;
use polyact_connectors::AppInfo;
use polyact_core::PolyActThread;
use polyact_core::PolyActThreadSettingsOverrides;
use polyact_core::ForkSnapshot;
use polyact_core::McpManager;
use polyact_core::NewThread;
use polyact_core::NotSubmittedReason;
#[cfg(test)]
use polyact_core::SessionMeta;
use polyact_core::StartThreadOptions;
use polyact_core::SteerSubmission;
use polyact_core::ThreadConfigSnapshot;
use polyact_core::ThreadManager;
use polyact_core::TurnInput;
use polyact_core::TurnInputRequest;
use polyact_core::TurnInputSubmission;
use polyact_core::TurnStartOptions;
use polyact_core::config::Config;
use polyact_core::config::ConfigOverrides;
use polyact_core::config::NetworkProxyAuditMetadata;
use polyact_core::config::edit::ConfigEdit;
use polyact_core::config::edit::ConfigEditsBuilder;
use polyact_core::connectors::AccessibleConnectorsStatus;
use polyact_core::exec::ExecCapturePolicy;
use polyact_core::exec::ExecExpiration;
use polyact_core::exec::ExecParams;
use polyact_core::exec_env::create_env;
use polyact_core::path_utils;
use polyact_core::sandboxing::SandboxPermissions;
use polyact_core::truncate_rollout_after_turn_id;
use polyact_core::truncate_rollout_before_turn_id;
use polyact_core::validate_environment_ids_and_cwds;
use polyact_core::windows_sandbox::WindowsSandboxLevelExt;
use polyact_core::windows_sandbox::WindowsSandboxSetupMode as CoreWindowsSandboxSetupMode;
use polyact_core::windows_sandbox::WindowsSandboxSetupRequest;
use polyact_core::windows_sandbox::sandbox_setup_is_complete;
use polyact_core_plugins::PluginInstallError as CorePluginInstallError;
use polyact_core_plugins::PluginInstallRequest;
use polyact_core_plugins::PluginReadRequest;
use polyact_core_plugins::PluginUninstallError as CorePluginUninstallError;
use polyact_core_plugins::PluginsManager;
use polyact_core_plugins::loader::load_plugin_apps;
use polyact_core_plugins::manifest::PluginManifestInterface;
use polyact_core_plugins::marketplace::MarketplaceError;
use polyact_core_plugins::marketplace::MarketplacePluginSource;
use polyact_core_plugins::marketplace_add::MarketplaceAddError;
use polyact_core_plugins::marketplace_add::MarketplaceAddRequest;
use polyact_core_plugins::marketplace_add::add_marketplace as add_marketplace_to_polyact_home;
use polyact_core_plugins::marketplace_remove::MarketplaceRemoveError;
use polyact_core_plugins::marketplace_remove::MarketplaceRemoveRequest as CoreMarketplaceRemoveRequest;
use polyact_core_plugins::marketplace_remove::remove_marketplace;
use polyact_core_plugins::remote::RemoteMarketplace;
use polyact_core_plugins::remote::RemoteMarketplaceSource;
use polyact_core_plugins::remote::RemotePluginCatalogError;
use polyact_core_plugins::remote::RemotePluginDetail as RemoteCatalogPluginDetail;
use polyact_core_plugins::remote::RemotePluginServiceConfig;
use polyact_core_plugins::remote::RemotePluginShareContext as RemoteCatalogPluginShareContext;
use polyact_core_plugins::remote::RemotePluginSummary as RemoteCatalogPluginSummary;
use polyact_exec_server::EnvironmentManager;
use polyact_exec_server::EnvironmentObservedStatus;
use polyact_exec_server::LOCAL_ENVIRONMENT_ID;
use polyact_exec_server::LOCAL_FS;
use polyact_features::FEATURES;
use polyact_features::Feature;
use polyact_features::Stage;
use polyact_feedback::PolyActFeedback;
use polyact_feedback::FeedbackAttachmentPath;
use polyact_feedback::FeedbackUploadOptions;
use polyact_git_utils::git_diff_to_remote;
use polyact_git_utils::resolve_root_git_project_for_trust;
use polyact_login::AuthManager;
use polyact_login::POLYACT_OPEN_APP_URL;
use polyact_login::PolyActAuth;
use polyact_login::LoginSuccessPage;
use polyact_login::LoginSuccessPageBrand;
use polyact_login::ServerOptions as LoginServerOptions;
use polyact_login::ShutdownHandle;
use polyact_login::complete_device_code_login;
use polyact_login::login_with_api_key;
use polyact_login::login_with_bedrock_api_key;
use polyact_login::oauth_client_id;
use polyact_login::request_device_code;
use polyact_login::run_login_server;
use polyact_mcp::McpRuntimeContext;
use polyact_mcp::McpServerStatusSnapshot;
use polyact_mcp::McpSnapshotDetail;
use polyact_mcp::collect_mcp_server_status_snapshot_with_detail;
use polyact_mcp::discover_supported_scopes;
use polyact_mcp::read_mcp_resource as read_mcp_resource_without_thread;
use polyact_mcp::resolve_oauth_scopes;
use polyact_memories_write::clear_memory_roots_contents;
use polyact_model_provider::create_model_provider;
use polyact_models_manager::collaboration_mode_presets::builtin_collaboration_mode_presets;
use polyact_protocol::ThreadId;
use polyact_protocol::config_types::CollaborationMode;
use polyact_protocol::config_types::ForcedLoginMethod;
use polyact_protocol::config_types::Personality;
use polyact_protocol::config_types::ReasoningSummary;
use polyact_protocol::config_types::TrustLevel;
use polyact_protocol::config_types::WindowsSandboxLevel;
use polyact_protocol::error::PolyActErr;
use polyact_protocol::error::Result as PolyActResult;
use polyact_protocol::models::ResponseItem;
use polyact_protocol::openai_models::ReasoningEffort;
use polyact_protocol::protocol::AdditionalContextEntry as CoreAdditionalContextEntry;
use polyact_protocol::protocol::AdditionalContextKind as CoreAdditionalContextKind;
use polyact_protocol::protocol::AgentStatus;
use polyact_protocol::protocol::ConversationAudioParams;
use polyact_protocol::protocol::ConversationSpeechParams;
use polyact_protocol::protocol::ConversationStartParams;
use polyact_protocol::protocol::ConversationStartTransport;
use polyact_protocol::protocol::ConversationTextParams;
use polyact_protocol::protocol::EnvironmentConfigState;
use polyact_protocol::protocol::EventMsg;
use polyact_protocol::protocol::McpAuthStatus as CoreMcpAuthStatus;
use polyact_protocol::protocol::Op;
use polyact_protocol::protocol::RealtimeVoicesList;
use polyact_protocol::protocol::ReviewRequest;
use polyact_protocol::protocol::ReviewTarget as CoreReviewTarget;
use polyact_protocol::protocol::SessionConfiguredEvent;
#[cfg(test)]
use polyact_protocol::protocol::SessionMetaLine;
use polyact_protocol::protocol::TurnEnvironmentRequest;
use polyact_protocol::protocol::W3cTraceContext;
use polyact_protocol::user_input::MAX_USER_INPUT_TEXT_CHARS;
use polyact_protocol::user_input::UserInput as CoreInputItem;
use polyact_rmcp_client::McpOAuthClientRegistration;
use polyact_rmcp_client::StreamableHttpRedirectMode;
use polyact_rmcp_client::perform_oauth_login_return_url;
use polyact_rollout::InitialHistory;
use polyact_rollout::ResumedHistory;
use polyact_rollout::RolloutItem;
use polyact_rollout::persisted_rollout_item;
use polyact_rollout::state_db::StateDbHandle;
use polyact_rollout::state_db::reconcile_rollout;
use polyact_state::ThreadMetadata;
use polyact_state::log_db::LogDbLayer;
use polyact_thread_store::ArchiveThreadParams as StoreArchiveThreadParams;
use polyact_thread_store::ArchiveThreadsParams as StoreArchiveThreadsParams;
use polyact_thread_store::ClearableField as StoreClearableField;
use polyact_thread_store::DeleteThreadsParams as StoreDeleteThreadsParams;
use polyact_thread_store::GitInfoPatch as StoreGitInfoPatch;
use polyact_thread_store::ItemSortKey as StoreItemSortKey;
use polyact_thread_store::ListItemsParams as StoreListItemsParams;
use polyact_thread_store::ListItemsPosition as StoreListItemsPosition;
use polyact_thread_store::ListThreadsParams as StoreListThreadsParams;
use polyact_thread_store::ListTimelineParams as StoreListTimelineParams;
use polyact_thread_store::ListTurnsParams as StoreListTurnsParams;
use polyact_thread_store::LoadThreadHistoryParams as StoreLoadThreadHistoryParams;
use polyact_thread_store::LocalThreadStore;
use polyact_thread_store::ReadThreadByRolloutPathParams as StoreReadThreadByRolloutPathParams;
use polyact_thread_store::ReadThreadParams as StoreReadThreadParams;
use polyact_thread_store::SearchThreadOccurrencesParams as StoreSearchThreadOccurrencesParams;
use polyact_thread_store::SearchThreadsParams as StoreSearchThreadsParams;
use polyact_thread_store::SortDirection as StoreSortDirection;
use polyact_thread_store::StoredThread;
use polyact_thread_store::StoredTurn;
use polyact_thread_store::StoredTurnItemsView;
use polyact_thread_store::StoredTurnStatus;
use polyact_thread_store::ThreadMetadataPatch as StoreThreadMetadataPatch;
use polyact_thread_store::ThreadRelationFilter as StoreThreadRelationFilter;
use polyact_thread_store::ThreadSortKey as StoreThreadSortKey;
use polyact_thread_store::ThreadStore;
use polyact_thread_store::ThreadStoreError;
use polyact_utils_absolute_path::AbsolutePathBuf;
use polyact_utils_pty::DEFAULT_OUTPUT_BYTES_CAP;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::io::Error as IoError;
use std::path::Path;
use std::path::PathBuf;
use std::result::Result;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;
use tokio::sync::Mutex;
use tokio::sync::SemaphorePermit;
use tokio::sync::broadcast;
use tokio::sync::oneshot;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use tokio_util::sync::DropGuard;
use tokio_util::task::TaskTracker;
use toml::Value as TomlValue;

use self::thread_list_state::ThreadListState;
use tracing::Instrument;
use tracing::error;
use tracing::info;
use tracing::warn;
use uuid::Uuid;

#[cfg(test)]
use polyact_app_server_protocol::ServerRequest;

pub(crate) mod account_processor;
mod apps_processor;
mod bedrock_auth;
mod catalog_processor;
mod command_exec_processor;
pub(crate) mod config_processor;
#[cfg(test)]
#[path = "request_processors/config_reload_tests.rs"]
mod config_reload_tests;
mod diagnostics;
mod environment_processor;
mod feedback_doctor_report;
mod feedback_processor;
mod feedback_rollout_history;
mod feedback_thread_index;
mod fs_processor;
mod git_processor;
mod initialize_processor;
mod marketplace_processor;
mod mcp_event_stream;
mod mcp_processor;
mod memory_status;
mod persisted_resume_settings;
mod plugins;
mod process_exec_processor;
mod projects;
mod remote_control_processor;
mod rollout;
mod search;
mod thread_attachments;
mod thread_enrichment;
mod thread_fork_goal;
mod thread_input;
pub(crate) mod thread_list_state;
mod thread_memory;
mod thread_processor;
mod thread_queue_processor;
mod thread_read_state;
mod thread_sections;
mod token_usage_replay;
mod turn_processor;
mod windows_sandbox_processor;

pub(crate) use account_processor::AccountRequestProcessor;
pub(crate) use apps_processor::AppsRequestProcessor;
pub(crate) use catalog_processor::CatalogRequestProcessor;
pub(crate) use command_exec_processor::CommandExecRequestProcessor;
pub(crate) use config_processor::ConfigRequestProcessor;
pub(crate) use diagnostics::read_server_diagnostics;
pub(crate) use environment_processor::EnvironmentRequestProcessor;
pub(crate) use feedback_processor::FeedbackRequestProcessor;
pub(crate) use fs_processor::FsRequestProcessor;
pub(crate) use git_processor::GitRequestProcessor;
pub(crate) use initialize_processor::InitializeRequestProcessor;
pub(crate) use marketplace_processor::MarketplaceRequestProcessor;
pub(crate) use mcp_event_stream::McpEventStreamReady;
pub(crate) use mcp_event_stream::McpEventStreams;
pub(crate) use mcp_processor::McpRequestProcessor;
pub(crate) use plugins::PluginRequestProcessor;
pub(crate) use process_exec_processor::ProcessExecRequestProcessor;
pub(crate) use projects::ProjectRequestProcessor;
pub(crate) use remote_control_processor::RemoteControlRequestProcessor;
pub(crate) use search::SearchRequestProcessor;
pub(crate) use thread_goal_processor::ThreadGoalRequestProcessor;
pub(crate) use thread_processor::ThreadRequestProcessor;
pub(crate) use thread_processor::ThreadResumeTarget;
pub(crate) use thread_processor::ThreadSearchDelivery;
pub(crate) use thread_queue_processor::ThreadQueueRequestProcessor;
pub(crate) use turn_processor::TurnRequestProcessor;
pub(crate) use windows_sandbox_processor::WindowsSandboxRequestProcessor;

use crate::error_code::internal_error;
use crate::error_code::invalid_request;
use crate::filters::compute_source_filters;
use crate::filters::source_kind_matches;
use crate::thread_state::ConnectionCapabilities;
use crate::thread_state::PendingThreadUnloads;
use crate::thread_state::ThreadListenerCommand;
use crate::thread_state::ThreadState;
use crate::thread_state::ThreadStateManager;
use token_usage_replay::restored_token_usage_turn_id;
use token_usage_replay::send_thread_token_usage_update_to_connection;

pub(crate) fn apply_live_thread_settings(
    thread: &mut Thread,
    loaded_thread: &PolyActThread,
    config_snapshot: &ThreadConfigSnapshot,
) {
    apply_thread_view_settings(
        thread,
        loaded_thread,
        config_snapshot.model.clone(),
        config_snapshot.reasoning_effort.clone(),
        config_snapshot
            .environment_selections()
            .iter()
            .map(Into::into)
            .collect(),
    );
}

fn apply_thread_view_settings(
    thread: &mut Thread,
    loaded_thread: &PolyActThread,
    model: String,
    reasoning_effort: Option<ReasoningEffort>,
    environments: Vec<ThreadEnvironment>,
) {
    thread.daybreak_program_propagation_enrolled =
        Some(loaded_thread.daybreak_program_propagation_enrolled());
    thread.model = Some(model);
    thread.reasoning_effort = reasoning_effort;
    thread.environments = Some(environments);
}

fn resolve_request_cwd(cwd: Option<PathBuf>) -> Result<Option<AbsolutePathBuf>, JSONRPCErrorError> {
    cwd.map(|cwd| {
        AbsolutePathBuf::relative_to_current_dir(path_utils::normalize_for_native_workdir(cwd))
            .map_err(|err| invalid_request(format!("invalid cwd: {err}")))
    })
    .transpose()
}

fn resolve_turn_environment_requests(
    thread_manager: &ThreadManager,
    environments: Option<Vec<TurnEnvironmentParams>>,
) -> Result<Option<Vec<TurnEnvironmentRequest>>, JSONRPCErrorError> {
    let Some(environments) = environments else {
        return Ok(None);
    };
    let mut requests = Vec::with_capacity(environments.len());
    for environment in environments {
        let environment_id = environment.environment_id;
        let cwd = environment
            .cwd
            .to_inferred_path_uri()
            .ok_or_else(|| {
                invalid_request(format!(
                    "invalid cwd for environment `{environment_id}`: path `{}` does not use absolute POSIX or Windows path syntax",
                    environment.cwd
                ))
            })?;
        let workspace_roots = environment
            .runtime_workspace_roots
            .map(|roots| {
                let mut resolved_roots = Vec::new();
                for root in roots {
                    let root = root.to_inferred_path_uri().ok_or_else(|| {
                        invalid_request(format!(
                            "invalid runtime workspace root for environment `{environment_id}`: path `{root}` does not use absolute POSIX or Windows path syntax"
                        ))
                    })?;
                    if !resolved_roots.contains(&root) {
                        resolved_roots.push(root);
                    }
                }
                Ok::<_, JSONRPCErrorError>(resolved_roots)
            })
            .transpose()?
            .unwrap_or_else(|| vec![cwd.clone()]);
        requests.push(TurnEnvironmentRequest {
            environment_id,
            cwd,
            workspace_roots,
            config: EnvironmentConfigState::FromThread,
        });
    }
    validate_environment_ids_and_cwds(
        &thread_manager.environment_manager(),
        requests
            .iter()
            .map(|request| (request.environment_id.as_str(), &request.cwd)),
    )
    .map_err(environment_selection_error)?;
    Ok(Some(requests))
}

/// Named catalog and OAuth requests must see providers approved since startup.
async fn config_for_provider(
    manager: &ConfigManager,
    provider_id: Option<&str>,
) -> Result<Arc<Config>, JSONRPCErrorError> {
    manager
        .load_non_project_config_with_provider(provider_id)
        .await
        .map(Arc::new)
        .map_err(|err| config_load_error(&err))
}

fn resolve_runtime_workspace_roots(workspace_roots: Vec<AbsolutePathBuf>) -> Vec<AbsolutePathBuf> {
    let mut resolved_roots = Vec::new();
    for root in workspace_roots {
        if !resolved_roots.iter().any(|existing| existing == &root) {
            resolved_roots.push(root);
        }
    }
    resolved_roots
}

pub(crate) mod config_errors;
mod request_errors;
mod thread_delete;
mod thread_goal_processor;
mod thread_lifecycle;
mod thread_resume_redaction;
mod thread_summary;

use self::config_errors::*;
use self::request_errors::*;
use self::thread_goal_processor::api_thread_goal_from_state;
use self::thread_lifecycle::*;
use self::thread_resume_redaction::*;
use self::thread_summary::*;

pub(crate) use self::thread_lifecycle::populate_thread_turns_from_history;
pub(crate) use self::thread_summary::thread_settings_updated_notification;

pub(crate) fn build_legacy_api_turns_from_rollout_items(items: &[RolloutItem]) -> Vec<Turn> {
    let mut builder = ThreadHistoryBuilder::new();
    for item in items {
        if let Some(item) =
            persisted_rollout_item(item, polyact_protocol::protocol::ThreadHistoryMode::Legacy)
        {
            builder.handle_rollout_item(item.as_ref());
        }
    }
    builder.finish()
}
