use super::*;
use crate::create_model_provider;
use pretty_assertions::assert_eq;
use xdcode_model_provider_info::ModelProviderCapabilities;

#[test]
fn capability_overrides_preserve_unspecified_provider_defaults() {
    for info in [
        ModelProviderInfo::default(),
        ModelProviderInfo::create_custom_provider(/*base_url*/ None),
        ModelProviderInfo {
            name: "Azure".to_string(),
            ..Default::default()
        },
    ] {
        let defaults = create_model_provider(info.clone(), /*auth_manager*/ None).capabilities();
        let provider = create_model_provider(
            ModelProviderInfo {
                capabilities: Some(ModelProviderCapabilities {
                    external_web_access: Some(false),
                    ..Default::default()
                }),
                ..info
            },
            /*auth_manager*/ None,
        );
        assert_eq!(
            provider.capabilities(),
            ProviderCapabilities {
                external_web_access: false,
                ..defaults
            },
        );
    }
}

#[test]
fn reasoning_text_replay_requires_an_explicit_override() {
    let info = ModelProviderInfo::create_custom_provider(/*base_url*/ None);
    assert!(
        !create_model_provider(info.clone(), /*auth_manager*/ None)
            .capabilities()
            .reasoning_text_replay
    );

    let enabled = create_model_provider(
        ModelProviderInfo {
            capabilities: Some(ModelProviderCapabilities {
                reasoning_text_replay: Some(true),
                ..Default::default()
            }),
            ..info
        },
        /*auth_manager*/ None,
    );
    assert!(enabled.capabilities().reasoning_text_replay);
}
