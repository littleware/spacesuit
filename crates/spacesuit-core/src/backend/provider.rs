use crate::{configuration::Digest, host_control::Id};

use super::ProviderStatus;

/// A typed provider request. The payload type is owned by the concrete
/// provider adapter; no generic JSON or string command crosses this seam.
pub struct ProviderRequest<T> {
    pub operation_id: Id,
    pub idempotency_key: Id,
    pub intent_digest: Digest,
    pub payload: T,
}

pub struct ProviderResponse<T> {
    pub operation_id: Id,
    pub idempotency_key: Id,
    pub status: ProviderStatus,
    pub receipt_digest: Option<Digest>,
    pub payload: T,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProviderFailure {
    pub retryable: bool,
    pub may_have_mutated: bool,
}

pub trait Provider {
    type Request;
    type Response;

    fn invoke(
        &mut self,
        request: ProviderRequest<Self::Request>,
    ) -> Result<ProviderResponse<Self::Response>, ProviderFailure>;
}
