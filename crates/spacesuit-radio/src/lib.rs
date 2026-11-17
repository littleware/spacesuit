//! Provider-neutral Radio contracts and authority core.
//!
//! Slack wire objects and Codex JSON-RPC frames terminate at adapters. This
//! crate exposes only the strict normalized records used by the trusted host
//! controller.

mod attachment;
mod codex_command_catalog;
mod collaboration_provider;
#[cfg(unix)]
mod collaboration_worker;
pub use collaboration_provider::{
    CollaborationProvider, CollaborationRoot, SlackCollaborationProvider,
};
mod contract;
mod controller;
mod driver;
mod driver_contract;
mod environment_session;
mod error;
mod hub;
#[cfg(unix)]
pub use hub::load_collaboration_credentials;
mod hub_collaboration_state;
#[cfg(unix)]
mod hub_ssh;
mod hub_state;
pub use hub_collaboration_state::{
    CollaborationEnvironment, CollaborationFiles, CollaborationProject,
    CollaborationReconciliation, CollaborationRegistration, CompanionBinding, CompanionSetup,
    CompanionSetupPhase, HubCollaborationState,
};
mod lifecycle;
#[cfg_attr(not(unix), allow(dead_code))]
mod mission_control;
mod mission_control_correlation;
#[cfg_attr(not(unix), allow(dead_code))]
mod provider_requests;
mod result;
mod runtime_controller_client;
mod service;
pub use provider_requests::{
    ProviderCreationContext, ProviderCreationMode, ProviderCreationOperation,
    ProviderCreationSelection, ProviderCreationSource, ProviderInteractionIntent,
    ProviderInteractionRequest, ProviderSetting, ProviderSettingsOperation,
};
mod slack;
#[cfg_attr(not(unix), allow(dead_code))]
mod slack_render;
mod slack_transport;
mod spool;
mod state;
mod store;

pub use attachment::{
    AcquiredAttachment, AttachmentAcquisition, AttachmentDestination, ProviderAttachmentIntent,
    ProviderAttachmentMetadata,
};
pub use codex_command_catalog::PINNED_CODEX_COMMAND_SOURCE_REVISION;
pub use contract::{
    AcceptedProviderCapabilities, AcknowledgementDisposition, ActionKind, ActionSource,
    ApprovalDecision, BoundedText, ConversationRole, DeliveryState, InboundAction,
    InboundAttachment, IngressTransport, JOB_ADMISSION_TTL_SECONDS, MAX_AGGREGATE_ATTACHMENT_BYTES,
    MAX_AGGREGATE_RESULT_BYTES, MAX_ATTACHMENT_BYTES, MAX_ATTACHMENTS,
    MAX_INGRESS_RETENTION_SECONDS, MAX_PENDING_OUTBOUND_RETENTION_SECONDS, MAX_QUEUED_JOBS,
    MAX_RESULT_FILE_BYTES, MAX_RESULT_FILES, MAX_SPOOL_BYTES_PER_BINDING,
    MAX_STAGING_RETENTION_SECONDS, MediaClass, NotificationHint, OpaqueRef, OutboundAttachment,
    OutboundPresentation, PROGRESS_POST_MINIMUM_INTERVAL_SECONDS, ProviderAcknowledgement,
    ProviderConversation, ProviderDeliveryReceipt, ProviderHealth, ProviderHealthState,
    ProviderIdentity, ProviderInboundEnvelope, ProviderInteractiveQuestion, ProviderModelOption,
    ProviderModelServiceTier, ProviderOutboundEnvelope, ProviderQuestionResponseMode,
    ProviderRoute, ProviderRouteCandidate, ProviderWatermark, QuestionChoiceDetails, RadioFence,
    RadioId, RadioTimestamp, RadioV1Limits, RemotePrincipal,
    environment_credential_replacement_ref,
};
pub use controller::{CodexDriverPort, RadioController};
pub use driver::{
    DriverStatusHandshake, MappedAttachmentResolver, NativeCodexDriver, StagedAttachmentResolver,
};
pub use driver_contract::{
    AcceptedAppServerTransports, AcceptedDriverCapabilities, AcceptedDriverCompatibility,
    DRIVER_CONTRACT_VERSION, DriverArchitecture, DriverAttachmentInput, DriverBinding,
    DriverCommand, DriverCommandEnvelope, DriverControlState, DriverConversationMessage,
    DriverEvent, DriverEventEnvelope, DriverModelOption, DriverModelServiceTier,
    DriverOperationState, DriverPreflightErrorCode, DriverPreflightRejection, DriverQuestionAnswer,
    DriverRouteBinding, DriverSelectionKind, DriverServerRequestState, DriverTerminalErrorCode,
    DriverTerminalOutcome, DriverThreadOperation, DriverThreadRecord, DriverThreadState,
    ExistingDriverThreadBinding, InnerApprovalCapability, InteractiveQuestion,
    NewDriverThreadBinding, PendingDriverRouteBinding, QuestionResponseMode,
    RequestUserInputCapability, TurnTarget, accepted_driver_compatibility,
};
pub use environment_session::{EnvironmentAppServerPoll, EnvironmentSession};
pub use error::{RadioError, RadioErrorCode};
pub use hub::{
    HubAdminFailure, HubAdminResponse, HubAdminResult, HubConfig, HubControlConfig,
    HubRuntimeError, HubStatus, MAX_HUB_ADMIN_BODY_BYTES, invoke_hub_admin, invoke_hub_admin_once,
    run_hub,
};
#[cfg(unix)]
pub use hub::{
    HubRadioService, HubSlackPumpStep, HubSlackRoutePort, HubSlackRouter, connect_hub_slack_router,
    open_hub_radio_service, select_provider_binding,
};
#[cfg(unix)]
pub use hub_ssh::{HubSshConnection, HubSshCredentialStore, HubSshReader, HubSshWriter};
pub use hub_state::{
    HUB_STATE_VERSION, HubAttachmentTarget, HubEnvironmentRoute, HubEnvironmentSessionRoute,
    HubLifecycleAction, HubLifecycleJob, HubLifecycleResult, HubLifecycleRetryProof,
    HubOutboxMetadata, HubOwnerLease, HubProjectRoute, HubProjectSetup, HubProjectSetupFailure,
    HubProviderAttachment, HubProviderRegistration, HubRadioMode, HubState, HubStateStore,
    HubThreadRoute, MAX_HUB_EVENT_DEDUP, MAX_HUB_LIFECYCLE_CYCLES, MAX_HUB_LIFECYCLE_JOBS,
    MAX_HUB_OUTBOX_METADATA, ProjectNotificationPolicy,
};
pub use lifecycle::{RadioUninstallInventory, RadioUninstallPreview, RadioUninstallScope};
pub use result::{CollectedResultFile, ResultArtifactSource};
pub use runtime_controller_client::{
    DEFAULT_RUNTIME_CONTROLLER_CONTROL_SOCKET, RuntimeControllerClient,
    RuntimeControllerClientError, RuntimeControllerClientErrorCode,
};
pub use service::{
    ProviderHistoryItem, ProviderPoll, ProviderReconciliation, RadioProviderPort, RadioService,
    RadioServiceStep,
};
pub use slack::{
    APP_TOKEN_SCOPES, BOT_TOKEN_SCOPES, SlackEventKind, escape_slack_text,
    parse_slack_attachment_text, parse_slack_hub_lifecycle, parse_slack_hub_resume,
    parse_slack_message, validate_slack_scopes,
};
pub use slack_transport::{
    OsSlackCredentialStore, SlackAuthIdentity, SlackConnection, SlackCredentialStore,
    SlackCredentials, SlackHubLifecycleDelivery, SlackHubResumeDelivery,
    SlackMissionControlAgentAction, SlackMissionControlAgentControl, SlackReceive,
    SlackRoutableDelivery, SlackRouteReceive, SlackSocket, SlackSocketDelivery, SlackSocketFrame,
    SlackSocketPayloadKind, SlackTransport, slack_project_channel_name,
};
pub use spool::{
    ContentKeyStore, EncryptedSpool, OsContentKeyStore, SpoolRecordIdentity, SpoolScope,
};
pub use state::{
    ActiveTurn, AuthorizedAction, IngestDisposition, JobState, LocalBindingTarget, PendingOutbound,
    RadioBinding, RadioCore, RadioJob, TargetedControl, ThreadLifecycle,
};
pub use store::RadioStateStore;

pub use provider_requests::{
    ProviderHomeOpened, ProviderLifecycleControl, ProviderNavigationRequest,
    ProviderNotificationRequest,
};
