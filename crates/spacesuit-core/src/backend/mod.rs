mod facade;
mod provider;

pub use facade::{OperationJournal, invoke, invoke_recorded_effect, invoke_recorded_operation};
pub use provider::{Provider, ProviderFailure, ProviderRequest, ProviderResponse};

use crate::host_control::ProviderDisposition;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProviderStatus {
    Succeeded,
    Failed,
    Partial,
    Unsupported,
}

impl From<ProviderStatus> for ProviderDisposition {
    fn from(value: ProviderStatus) -> Self {
        match value {
            ProviderStatus::Succeeded => Self::Succeeded,
            ProviderStatus::Failed => Self::Failed,
            ProviderStatus::Partial => Self::Partial,
            ProviderStatus::Unsupported => Self::Unsupported,
        }
    }
}
