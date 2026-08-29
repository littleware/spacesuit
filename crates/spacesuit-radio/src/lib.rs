//! Provider-neutral Radio contracts and authority core.
//!
//! Slack wire objects and Codex JSON-RPC frames terminate at adapters. This
//! crate exposes only the strict normalized records used by the trusted host
//! controller.

mod attachment;
mod contract;
mod controller;
mod driver;
mod driver_contract;
mod error;
mod lifecycle;
mod result;
mod service;
mod setup;
mod slack;
mod slack_transport;
mod spool;
mod state;
mod store;

pub use attachment::{
    AcquiredAttachment, AttachmentAcquisition, AttachmentDestination, ProviderAttachmentIntent,
    ProviderAttachmentMetadata,
};
pub use contract::{
    AcceptedProviderCapabilities, AcknowledgementDisposition, ActionKind, ActionSource,
    ApprovalDecision, BoundedText, DeliveryState, InboundAction, InboundAttachment,
    JOB_ADMISSION_TTL_SECONDS, MAX_AGGREGATE_ATTACHMENT_BYTES, MAX_AGGREGATE_RESULT_BYTES,
    MAX_ATTACHMENT_BYTES, MAX_ATTACHMENTS, MAX_INGRESS_RETENTION_SECONDS,
    MAX_PENDING_OUTBOUND_RETENTION_SECONDS, MAX_QUEUED_JOBS, MAX_RESULT_FILE_BYTES,
    MAX_RESULT_FILES, MAX_SPOOL_BYTES_PER_BINDING, MAX_STAGING_RETENTION_SECONDS, MediaClass,
    NotificationHint, OpaqueRef, OutboundAttachment, OutboundPresentation,
    PROGRESS_POST_MINIMUM_INTERVAL_SECONDS, ProviderAcknowledgement, ProviderConversation,
    ProviderDeliveryReceipt, ProviderHealth, ProviderHealthState, ProviderIdentity,
    ProviderInboundEnvelope, ProviderInteractiveQuestion, ProviderOutboundEnvelope,
    ProviderQuestionResponseMode, ProviderWatermark, RadioId, RadioTimestamp, RadioV1Limits,
    RemotePrincipal,
};
pub use controller::{CodexDriverPort, RadioController};
pub use driver::{
    DriverStatusHandshake, MappedAttachmentResolver, NativeCodexDriver, StagedAttachmentResolver,
};
pub use driver_contract::{
    AcceptedAppServerTransports, AcceptedDriverCapabilities, AcceptedDriverCompatibility,
    DRIVER_CONTRACT_VERSION, DriverArchitecture, DriverAttachmentInput, DriverCommand,
    DriverCommandEnvelope, DriverControlState, DriverControllerLease, DriverControllerOwner,
    DriverControllerPhase, DriverEvent, DriverEventEnvelope, DriverPreflightErrorCode,
    DriverPreflightRejection, DriverQuestionAnswer, DriverServerRequestState,
    DriverTerminalErrorCode, DriverTerminalOutcome, DriverThreadBinding,
    ExistingDriverThreadBinding, InnerApprovalCapability, InteractiveQuestion,
    NewDriverThreadBinding, QuestionResponseMode, RequestUserInputCapability, TurnTarget,
    accepted_driver_compatibility,
};
pub use error::{RadioError, RadioErrorCode};
pub use lifecycle::{RadioUninstallInventory, RadioUninstallPreview, RadioUninstallScope};
pub use result::{CollectedResultFile, ResultArtifactSource};
pub use service::{
    ProviderHistoryItem, ProviderPoll, ProviderReconciliation, RadioProviderPort, RadioService,
    RadioServiceStep,
};
pub use setup::{
    RadioHostConfiguration, RadioPairing, RadioPairingCandidate, RadioPairingIntent,
    RadioServiceState, RadioSetupStore, SLACK_DISCLOSURE_VERSION,
};
pub use slack::{
    APP_TOKEN_SCOPES, BOT_TOKEN_SCOPES, SlackEventKind, escape_slack_text,
    parse_slack_attachment_text, parse_slack_message, validate_slack_scopes,
};
pub use slack_transport::{
    OsSlackCredentialStore, SlackAuthIdentity, SlackConnection, SlackCredentialStore,
    SlackCredentials, SlackPairingObservation, SlackPairingPoll, SlackReceive, SlackSocket,
    SlackSocketDelivery, SlackSocketFrame, SlackSocketPayloadKind, SlackTransport,
};
pub use spool::{
    ContentKeyStore, EncryptedSpool, OsContentKeyStore, SpoolRecordIdentity, SpoolScope,
};
pub use state::{
    ActiveTurn, AuthorizedAction, ControllerLease, ControllerRole, IngestDisposition, JobState,
    LocalBindingTarget, PendingOutbound, RadioBinding, RadioCore, RadioJob, TargetedControl,
};
pub use store::RadioStateStore;
