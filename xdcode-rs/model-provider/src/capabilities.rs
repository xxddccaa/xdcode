//! Provider capability defaults and resolution of custom provider overrides.

use xdcode_api::is_azure_responses_provider;
use xdcode_model_provider_info::ModelProviderInfo;
use xdcode_model_provider_info::RemoteCompactionSupport;

/// Optional provider-backed features that Xdcode may expose at runtime.
///
/// These capabilities are a provider-owned upper bound. Model and turn settings
/// can further restrict the functionality exposed to the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderCapabilities {
    /// Whether requests may include the Responses API `reasoning.summary` parameter.
    pub reasoning_summaries: bool,
    pub image_generation: bool,
    pub web_search: bool,
    pub external_web_access: bool,
    pub remote_compaction: RemoteCompactionSupport,
    /// Whether requests must replay earlier reasoning content that has no
    /// `reasoning_text` entry. Content with a `reasoning_text` entry is always replayed.
    pub reasoning_text_replay: bool,
}

impl Default for ProviderCapabilities {
    fn default() -> Self {
        Self {
            reasoning_summaries: true,
            image_generation: true,
            web_search: true,
            external_web_access: true,
            remote_compaction: RemoteCompactionSupport::Unsupported,
            reasoning_text_replay: false,
        }
    }
}

impl ProviderCapabilities {
    pub(crate) fn from_config(info: &ModelProviderInfo) -> Self {
        let defaults = Self {
            remote_compaction: if info.is_hosted_provider()
                || is_azure_responses_provider(&info.name, info.base_url.as_deref())
            {
                RemoteCompactionSupport::V2
            } else {
                RemoteCompactionSupport::Unsupported
            },
            ..Self::default()
        };
        let overrides = info.capabilities.unwrap_or_default();
        Self {
            external_web_access: overrides
                .external_web_access
                .unwrap_or(defaults.external_web_access),
            remote_compaction: overrides
                .remote_compaction
                .unwrap_or(defaults.remote_compaction),
            reasoning_text_replay: overrides
                .reasoning_text_replay
                .unwrap_or(defaults.reasoning_text_replay),
            ..defaults
        }
    }
}

#[cfg(test)]
#[path = "capabilities_tests.rs"]
mod tests;
