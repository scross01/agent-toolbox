//! Endpoint normalisation and provider display names.

/// Normalise a declared base URL to the OpenAI/Codex style definition: the
/// scheme, host, port and path prefix, with the operation suffix
/// (`/chat/completions`, `/responses`, `/messages`, …), a trailing API
/// version segment (`v1`, `v4`, `v1beta`, …), a default port, a trailing
/// slash, userinfo and any query or fragment removed. Two spellings of one
/// endpoint — `https://API.OpenAI.com:443/v1/`,
/// `https://api.openai.com/v1/chat/completions` and `https://api.openai.com`
/// — normalise to one string, which is what makes the endpoint usable as
/// an identifier. The version strip is what separates real endpoints:
/// `https://api.z.ai/api/coding/paas` and `…/api/coding/paas/v4` are one
/// provider (the coding plan), while `https://api.z.ai/api/paas/v4` —
/// the regular, credits-based API — is another, because its path prefix
/// differs before the version. A value that is not a URL (an env template,
/// a bare host) has no normalised form.
/// An API version path segment: `v1`, `v12`, `v1beta`, `v2alpha1`.
/// A segment like `vibe` is not one — the digits must come first.
pub(in crate::providers) fn is_version_segment(segment: &str) -> bool {
    let Some(rest) = segment.strip_prefix('v') else {
        return false;
    };
    let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return false;
    }
    let tail = &rest[digits..];
    tail.is_empty()
        || ["alpha", "beta"].iter().any(|stage| {
            tail.strip_prefix(stage)
                .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
        })
}

pub fn normalize_endpoint(raw: &str) -> Option<String> {
    let raw = raw
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .strip_prefix("@url:")
        .unwrap_or(raw.trim());
    let (scheme, rest) = raw.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    // Userinfo may carry a credential; it is never part of an endpoint.
    let hostport = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = match hostport.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            (host, Some(port))
        }
        _ => (hostport, None),
    };
    if host.is_empty() || host.contains('{') {
        return None;
    }
    let host = host.to_ascii_lowercase();
    let default_port = matches!(
        (scheme.as_str(), port),
        ("https", Some("443")) | ("http", Some("80"))
    );
    let authority = match (port, default_port) {
        (Some(port), false) => format!("{host}:{port}"),
        _ => host,
    };
    let mut path = &rest[authority_end..];
    // Drop query and fragment: a signed URL's grant must not become part of
    // an identifier, nor be carried into output.
    if let Some(cut) = path.find(['?', '#']) {
        path = &path[..cut];
    }
    // An env template in the path cannot be resolved without the process
    // environment, and guessing would invent an endpoint.
    if path.contains('{') {
        return None;
    }
    let mut segments: Vec<&str> = path
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    // A generateContent call names its model in the operation segment
    // (`/models/{model}:generateContent`): both go, leaving the base.
    if segments
        .last()
        .is_some_and(|last| last == &"generateContent" || last.ends_with(":generateContent"))
    {
        segments.pop();
        if segments.last() == Some(&"models") {
            segments.pop();
        }
    }
    for suffix in [
        vec!["chat", "completions"],
        vec!["responses"],
        vec!["messages"],
        vec!["completions"],
        vec!["generateContent"],
    ] {
        if segments.len() >= suffix.len() && segments[segments.len() - suffix.len()..] == suffix[..]
        {
            segments.truncate(segments.len() - suffix.len());
            break;
        }
    }
    // A trailing version segment names the API revision, not the provider:
    // `/v1`, `/v4` and no version at all are the same endpoint once the
    // operation is gone. Only the last segment goes, so a version in the
    // middle of a longer prefix is untouched.
    if segments.last().is_some_and(|s| is_version_segment(s)) {
        segments.pop();
    }
    let path = if segments.is_empty() {
        String::new()
    } else {
        format!("/{}", segments.join("/"))
    };
    Some(format!("{scheme}://{authority}{path}"))
}

/// The documented base URL of a well-known provider id, for declarations
/// that name the provider without declaring an endpoint (an OAuth sign-in,
/// an auth-store entry). Only ids whose endpoint is public and stable are
/// listed; anything else stays unknown rather than guessed. Values are
/// already in normalised form — version segment stripped — so an implicit
/// sign-in and a declared `…/v1` base URL group together.
pub fn canonical_endpoint(name: &str) -> Option<&'static str> {
    // Matched on the squashed id, so `command-code`, `freebuff-cli` and
    // `zai-coding-plan` find the same entries as their compact spellings.
    Some(match squash(name).as_str() {
        "openai" => "https://api.openai.com",
        "anthropic" => "https://api.anthropic.com",
        "google" | "gemini" | "googlegemini" => "https://generativelanguage.googleapis.com",
        "githubcopilot" | "copilot" => "https://api.githubcopilot.com",
        "openrouter" => "https://openrouter.ai/api",
        "mistral" => "https://api.mistral.ai",
        "ollama" => "http://127.0.0.1:11434",
        "groq" => "https://api.groq.com/openai",
        "deepseek" => "https://api.deepseek.com",
        "moonshot" | "moonshotai" => "https://api.moonshot.ai",
        "zai" | "zhipu" => "https://api.z.ai/api/paas",
        "xai" => "https://api.x.ai",
        "xiaomitokenplansgp" => "https://token-plan-sgp.xiaomimimo.com",
        "hyper" => "https://hyper.charm.land",
        "hanzo" => "https://api.hanzo.ai",
        "opencode" => "https://opencode.ai/inference/openai",
        "opencodego" => "https://opencode.ai/inference/go/openai",
        "requesty" => "https://router.requesty.ai",
        "nvidia" => "https://integrate.api.nvidia.com",
        "inception" => "https://api.inceptionlabs.ai",
        "infron" => "https://llm.onerouter.pro",
        "cline" => "https://api.cline.bot/api",
        "commandcode" => "https://api.commandcode.ai/provider",
        "aihubmix" => "https://aihubmix.com",
        "cherryai" => "https://api.cherry-ai.com",
        "cherryin" => "https://open.cherryin.net",
        "siliconflow" => "https://api.siliconflow.com",
        "together" | "togetherai" => "https://api.together.ai",
        "zaicodingplan" => "https://api.z.ai/api/coding/paas",
        "zhipuaicodingplan" => "https://open.bigmodel.cn/api/coding/paas",
        "lmstudio" => "http://localhost:1234",
        "metaai" => "https://api.meta.ai",
        "freebuff" | "manicode" | "codebuff" => "https://www.codebuff.com/api",
        // Azure OpenAI is per-resource (`AZURE_OPENAI_ENDPOINT`), and the gptme
        // cloud URL comes from the login token or `GPTME_CLOUD_BASE_URL`.
        // Neither has a fixed default to claim.
        _ => return None,
    })
}

/// The endpoint a declaration carries: its declared URL normalised, or the
/// canonical endpoint of a well-known provider name.
pub(in crate::providers) fn endpoint_for(name: &str, declared: Option<&str>) -> Option<String> {
    declared
        .and_then(normalize_endpoint)
        .or_else(|| canonical_endpoint(name).map(str::to_string))
}

pub(in crate::providers) fn is_loopback(endpoint: &str) -> bool {
    let Some((_, rest)) = endpoint.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // Userinfo never identifies the host.
    let hostport = authority.rsplit('@').next().unwrap_or(authority);
    let (host, _port) = match hostport.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            (host, Some(port))
        }
        _ => (hostport, None),
    };
    matches!(
        host.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "[::1]" | "::1"
    )
}

/// A provider name with separators removed and case folded, so `llama.cpp`,
/// `llama-cpp` and `llamacpp` compare equal.
pub(in crate::providers) fn squash(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The consistent display name for a well-known provider id: OpenAI,
/// Anthropic, Ollama, Poolside, llama.cpp — one spelling everywhere,
/// whatever the declaring file happened to write.
pub(in crate::providers) fn canonical_display_name(squashed: &str) -> Option<&'static str> {
    Some(match squashed {
        "openai" | "chatgpt" => "OpenAI",
        "anthropic" | "claude" => "Anthropic",
        "google" => "Google",
        "gemini" | "googlegemini" => "Google Gemini",
        "vertexai" => "Google Vertex AI",
        "copilot" | "githubcopilot" => "GitHub Copilot",
        "mistral" => "Mistral",
        "ollama" => "Ollama",
        "llamacpp" | "llama" => "llama.cpp",
        "lmstudio" => "LM Studio",
        "zai" | "zhipu" | "zhipuai" => "Z.ai",
        "kimi" => "Kimi",
        "moonshot" | "moonshotai" => "Moonshot AI",
        "deepseek" => "DeepSeek",
        "groq" => "Groq",
        "xai" => "xAI",
        "grok" => "Grok",
        "minimax" => "MiniMax",
        "qwen" => "Qwen",
        "poolside" => "Poolside",
        "hyper" | "charmhyper" => "Charm Hyper",
        "openrouter" => "OpenRouter",
        "requesty" => "Requesty",
        "nvidia" => "NVIDIA",
        "azure" => "Azure OpenAI",
        "gptme" => "gptme",
        "opencode" => "OpenCode",
        "opencodego" => "OpenCode Go",
        "xiaomi" | "mimo" | "xiaomimimo" => "Xiaomi MiMo",
        "meta" => "Meta",
        "metaai" => "Meta AI",
        "aihubmix" => "AIHubMix",
        "siliconflow" => "SiliconFlow",
        "cherryin" => "CherryIN",
        "cherryai" => "CherryAI",
        "commandcode" => "Command Code",
        "perplexity" => "Perplexity",
        "cohere" => "Cohere",
        "together" => "Together AI",
        "fireworks" => "Fireworks AI",
        _ => return None,
    })
}

/// The display name an endpoint's host belongs to, for the well-known
/// provider hosts. A local host naming its server (`ollama.home.lan`)
/// counts; an unrelated gateway host does not.
pub(in crate::providers) fn host_display_name(endpoint: &str) -> Option<&'static str> {
    let rest = endpoint.split_once("://").map(|(_, rest)| rest)?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority.rsplit('@').next()?;
    let host = hostport
        .rsplit_once(':')
        .filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit()))
        .map(|(host, _)| host)
        .unwrap_or(hostport)
        .to_ascii_lowercase();
    if host.contains("ollama") {
        return Some("Ollama");
    }
    if host == "opencode.ai" {
        // The Go subscription lives under /inference/go; a path segment
        // prefix match keeps /inference/google from being named Go.
        let path = endpoint
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or(endpoint)
            .split(['?', '#'])
            .next()
            .unwrap_or("");
        let after_inference = path
            .split_once("/inference/")
            .map(|(_, tail)| tail)
            .unwrap_or("");
        if after_inference == "go" || after_inference.starts_with("go/") {
            return Some("OpenCode Go");
        }
    }
    if (host == "localhost" || host == "127.0.0.1") && endpoint.contains(":1234") {
        return Some("LM Studio");
    }
    Some(match host.as_str() {
        "api.openai.com" => "OpenAI",
        "api.anthropic.com" => "Anthropic",
        "generativelanguage.googleapis.com" => "Google Gemini",
        "api.githubcopilot.com" => "GitHub Copilot",
        "api.mistral.ai" => "Mistral",
        "api.deepseek.com" => "DeepSeek",
        "api.groq.com" => "Groq",
        "api.x.ai" => "xAI",
        "api.z.ai" => "Z.ai",
        "api.moonshot.ai" => "Moonshot AI",
        "api.inceptionlabs.ai" => "Inception",
        "llm.onerouter.pro" => "Infron",
        "api.cline.bot" => "Cline",
        "api.commandcode.ai" => "Command Code",
        "open.cherryin.net" => "CherryIN",
        "api.siliconflow.com" | "api.siliconflow.cn" => "SiliconFlow",
        "api.together.ai" => "Together AI",
        "api.meta.ai" => "Meta AI",
        "www.codebuff.com" => "Freebuff",
        "opencode.ai" => "OpenCode",
        "api.augureai.ca" => "Augure",
        _ if host == "openrouter.ai" || host.ends_with(".openrouter.ai") => "OpenRouter",
        _ if host.contains("minimax") => "MiniMax",
        _ if host.ends_with("xiaomimimo.com") => "Xiaomi MiMo",
        _ if host == "aihubmix.com" => "AIHubMix",
        _ => return None,
    })
}

/// Known ids embedded in a longer single-token declared id
/// (`zai-coding-plan`, `ollama.home.lan`), longest first so the most
/// specific name wins. Short ids are left out: too many unrelated names
/// contain them by accident.
pub(in crate::providers) const EMBEDDED_IDS: &[&str] = &[
    "githubcopilot",
    "googlegemini",
    "xiaomimimo",
    "openrouter",
    "anthropic",
    "deepseek",
    "llamacpp",
    "lmstudio",
    "moonshotai",
    "perplexity",
    "aihubmix",
    "poolside",
    "minimax",
    "mistral",
    "ollama",
    "openai",
    "vertexai",
    "copilot",
    "gemini",
    "google",
    "moonshot",
    "xiaomi",
    "zhipuai",
    "fireworks",
    "together",
    "cohere",
    "zhipu",
    "zai",
];

/// Title-case an id-like declared name (`cherry-gateway` → `Cherry Gateway`)
/// so custom providers read with the same capitalisation as named ones.
/// Names that are not id-like — a proper name with spaces, a camelCase
/// label — are kept exactly as declared.
pub(in crate::providers) fn title_case_id(name: &str) -> String {
    if !name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return name.to_string();
    }
    let titled: Vec<String> = name
        .split(['-', '_', '.'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect();
    if titled.is_empty() {
        name.to_string()
    } else {
        titled.join(" ")
    }
}

/// The display name for a declaration: the canonical spelling for a known
/// provider, its endpoint host's name for an id-like declared name, an
/// embedded known id, else the declared name title-cased when it is
/// id-like. A multi-word proper name (`Z.ai GLM Coding Plan`) is kept as
/// declared — it is already a display name, and the snippet beside it
/// shows the raw file text either way.
pub(in crate::providers) fn display_name(name: &str, endpoint: Option<&str>) -> String {
    let clean = name.trim();
    let squashed = squash(clean);
    if let Some(canonical) = canonical_display_name(&squashed) {
        return canonical.to_string();
    }
    if !clean.contains(char::is_whitespace) {
        if let Some(ep) = endpoint {
            if let Some(canonical) = host_display_name(ep) {
                return canonical.to_string();
            }
        }
        for needle in EMBEDDED_IDS {
            if squashed.contains(needle) {
                if let Some(canonical) = canonical_display_name(needle) {
                    return canonical.to_string();
                }
            }
        }
        // A bare hostname names an endpoint-type connection (`api.example.com`
        // from Nod's compatible providers): kept as written rather than
        // title-cased into words.
        if clean.contains('.') && clean.chars().all(|c| c.is_ascii_alphabetic() || c == '.') {
            return clean.to_string();
        }
        return title_case_id(clean);
    }
    clean.to_string()
}
