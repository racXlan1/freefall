//! Fallback for missing API metadata. Image input is independent of endpoint,
//! tool support and account access. Never infer it from a model name prefix.

pub fn vision(provider: &str, model: &str) -> Option<bool> {
    match provider {
        // https://api-docs.deepseek.com/api/list-models/
        // https://api-docs.deepseek.com/quick_start/pricing/ (retired aliases)
        "deepseek" => match model {
            "deepseek-flash" | "deepseek-v4-flash" | "deepseek-v4-flash-vision-exp" => Some(true),
            "deepseek-v4-pro" => Some(false),
            _ => None,
        },
        "qwen" => qwen_vision(model),
        "openai" => openai_vision(model),
        "openrouter" if model == "openai/gpt-4o-mini" => Some(true),
        _ => None,
    }
}

// https://help.aliyun.com/zh/model-studio/vision
// https://help.aliyun.com/zh/model-studio/qwen-api-via-openai-chat-completions
// Per-model input modalities take precedence over general family descriptions.
// https://help.aliyun.com/zh/model-studio/qwen3-7-max
// https://help.aliyun.com/zh/model-studio/qwen3-8-2-4t-a95b
fn qwen_vision(model: &str) -> Option<bool> {
    match model {
        "qwen4-max"
        | "qwen4-35b-a3b"
        | "qwen3.8-max"
        | "qwen3.8-max-0902"
        | "qwen3.8-flash"
        | "qwen3.8-27b"
        | "qwen3.8-omni-flash"
        | "qwen3.7-max-2026-06-08"
        | "qwen3.7-plus"
        | "qwen3.7-plus-2026-05-26"
        | "qwen3.7-flash"
        | "qwen3.7-flash-2026-07-15"
        | "qwen3.6-plus"
        | "qwen3.6-plus-2026-04-02"
        | "qwen3.6-flash"
        | "qwen3.6-flash-2026-04-16"
        | "qwen3.6-27b"
        | "qwen3.6-35b-a3b"
        | "qwen3.5-plus"
        | "qwen3.5-plus-2026-02-15"
        | "qwen3.5-plus-2026-04-20"
        | "qwen3.5-flash"
        | "qwen3.5-flash-2026-02-23"
        | "qwen3.5-397b-a17b"
        | "qwen3.5-122b-a10b"
        | "qwen3.5-27b"
        | "qwen3.5-35b-a3b"
        | "qwen3.5-omni-plus"
        | "qwen3.5-omni-plus-2026-03-15"
        | "qwen3.5-omni-flash"
        | "qwen3.5-omni-flash-2026-03-15"
        | "qwen3-omni-flash"
        | "qwen3-vl-plus"
        | "qwen3-vl-flash"
        | "qwen3-vl-235b-a22b-instruct"
        | "qwen3-vl-235b-a22b-thinking"
        | "qwen3-vl-30b-a3b-instruct"
        | "qwen3-vl-30b-a3b-thinking"
        | "qwen3-vl-32b-instruct"
        | "qwen3-vl-32b-thinking"
        | "qwen3-vl-8b-instruct"
        | "qwen3-vl-8b-thinking"
        | "qwen2.5-vl-72b-instruct"
        | "qwen2.5-vl-32b-instruct"
        | "qwen2.5-vl-7b-instruct"
        | "qwen-vl-max"
        | "qwen-vl-max-latest"
        | "qwen-vl-plus"
        | "qwen-vl-plus-latest" => Some(true),
        "qwen3.8-2.4t-a95b"
        | "qwen3.7-max"
        | "qwen3.7-max-preview"
        | "qwen3.7-max-2026-05-17"
        | "qwen3.7-max-2026-05-20"
        | "qwen3-max"
        | "qwen3-max-preview"
        | "qwen3-coder-plus"
        | "qwen3-coder-flash"
        | "qwen-plus"
        | "qwen-plus-latest"
        | "qwen-flash"
        | "qwen-max"
        | "qwen-max-latest"
        | "qwen-turbo"
        | "qwen-turbo-latest" => Some(false),
        _ => None,
    }
}

// https://developers.openai.com/api/docs/models/ (see Modalities on each model card).
fn openai_vision(model: &str) -> Option<bool> {
    match model {
        "gpt-6.3-astra"
        | "gpt-6.2-astra"
        | "gpt-6.2-sol"
        | "gpt-6.1-sol"
        | "gpt-6.1-terra"
        | "gpt-6-astra"
        | "gpt-6-sol"
        | "gpt-6-luna"
        | "gpt-5.6"
        | "gpt-5.6-sol"
        | "gpt-5.6-terra"
        | "gpt-5.6-luna"
        | "gpt-5.5"
        | "gpt-5.5-2026-04-23"
        | "gpt-5.5-pro"
        | "gpt-5.5-pro-2026-04-23"
        | "gpt-5.4"
        | "gpt-5.4-2026-03-05"
        | "gpt-5.4-pro"
        | "gpt-5.4-pro-2026-03-05"
        | "gpt-5.4-mini"
        | "gpt-5.4-mini-2026-03-17"
        | "gpt-5.4-nano"
        | "gpt-5.4-nano-2026-03-17"
        | "gpt-5.3-codex"
        | "gpt-5.2"
        | "gpt-5.2-2025-12-11"
        | "gpt-5.2-pro"
        | "gpt-5.2-pro-2025-12-11"
        | "gpt-5.1"
        | "gpt-5.1-2025-11-13"
        | "gpt-5"
        | "gpt-5-2025-08-07"
        | "gpt-5-mini"
        | "gpt-5-mini-2025-08-07"
        | "gpt-5-nano"
        | "gpt-5-nano-2025-08-07"
        | "gpt-5-pro"
        | "gpt-5-pro-2025-10-06"
        | "gpt-4.1"
        | "gpt-4.1-2025-04-14"
        | "gpt-4.1-mini"
        | "gpt-4.1-mini-2025-04-14"
        | "gpt-4.1-nano"
        | "gpt-4.1-nano-2025-04-14"
        | "gpt-4o"
        | "gpt-4o-2024-05-13"
        | "gpt-4o-2024-08-06"
        | "gpt-4o-2024-11-20"
        | "gpt-4o-mini"
        | "gpt-4o-mini-2024-07-18"
        | "gpt-4-turbo"
        | "gpt-4-turbo-2024-04-09"
        | "o1"
        | "o1-2024-12-17"
        | "o3"
        | "o3-2025-04-16"
        | "o4-mini"
        | "o4-mini-2025-04-16" => Some(true),
        "gpt-4" | "gpt-3.5-turbo" | "o1-mini" | "o1-preview" | "o3-mini" | "o3-mini-2025-01-31" => {
            Some(false)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::vision;

    #[test]
    fn respects_model_specific_exceptions() {
        assert_eq!(vision("deepseek", "deepseek-v4-flash"), Some(true));
        assert_eq!(vision("deepseek", "deepseek-v4-pro"), Some(false));
        assert_eq!(vision("qwen", "qwen3.7-max"), Some(false));
        assert_eq!(vision("qwen", "qwen3.7-max-2026-06-08"), Some(true));
        assert_eq!(vision("qwen", "qwen3.8-2.4t-a95b"), Some(false));
        assert_eq!(vision("qwen", "qwen4-max"), Some(true));
        assert_eq!(vision("openai", "gpt-5.4-mini-2026-03-17"), Some(true));
        assert_eq!(vision("openai", "o3-mini"), Some(false));
    }

    #[test]
    fn never_guesses_for_unknown_models_or_providers() {
        assert_eq!(vision("deepseek", "deepseek-flash-preview"), None);
        assert_eq!(vision("qwen", "qwen3.7-max-2099-01-01"), None);
        assert_eq!(vision("openai", "gpt-4o-unknown"), None);
        assert_eq!(vision("other", "gpt-4o"), None);
    }
}
