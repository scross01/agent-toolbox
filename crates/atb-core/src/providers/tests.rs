use super::pipeline::{dedupe, group};
use super::*;

/// The snippet starts at the line its provenance names: the panel numbers the
/// snippet from that line, so a leading context line would be numbered as the
/// entry and the whole excerpt would read one line early.
#[test]
fn a_snippet_starts_at_its_reported_line() {
    let raw = "{\n  \"a\": 1,\n  \"b\": {\n    \"baseURL\": \"https://x\"\n  }\n}\n";
    let (snippet, line) = read::snippet_at(raw, &["\"b\""]);
    assert_eq!(line, Some(3));
    assert_eq!(
        snippet.lines().next().map(str::trim_start),
        Some("\"b\": {")
    );
}

/// A provider stays active when the selected model is not its last entry: the
/// flag is ORed across the group's model rows.
#[test]
fn a_factory_provider_is_active_when_any_model_entry_is_selected() {
    let doc = serde_json::json!({
        "model": "first",
        "customModels": [
            { "provider": "acme", "baseUrl": "https://acme.example/v1", "model": "first" },
            { "provider": "acme", "baseUrl": "https://acme.example/v1", "model": "second" }
        ]
    });
    let decls = read_factory(
        "factory",
        &doc,
        &doc.to_string(),
        std::path::Path::new("/home/u/.factory/settings.json"),
        "~/.factory/settings.json",
    )
    .expect("factory reads");
    assert_eq!(decls.len(), 1);
    assert!(
        decls[0].decl.active,
        "the first selected model stays active"
    );
}

#[test]
fn provider_names_read_consistently() {
    // The spellings files actually use, and the one name each reads as
    // everywhere: poolside is Poolside, ollama is Ollama, in every agent.
    for (declared, expected) in [
        ("openai", "OpenAI"),
        ("anthropic", "Anthropic"),
        ("gemini", "Google Gemini"),
        ("google", "Google"),
        ("ollama", "Ollama"),
        ("llamacpp", "llama.cpp"),
        ("llama.cpp", "llama.cpp"),
        ("poolside", "Poolside"),
        ("zhipu", "Z.ai"),
        ("zai-coding-plan", "Z.ai"),
        ("deepseek", "DeepSeek"),
        ("moonshot-ai", "Moonshot AI"),
        ("aihubmix.com", "AIHubMix"),
        ("requesty", "Requesty"),
        ("nvidia", "NVIDIA"),
        ("azure", "Azure OpenAI"),
        ("gptme", "gptme"),
        ("opencode-go", "OpenCode Go"),
        ("hyper", "Charm Hyper"),
        ("cherry-gateway", "Cherry Gateway"),
        ("ossington", "Ossington"),
        ("lmstudio", "LM Studio"),
    ] {
        assert_eq!(display_name(declared, None), expected, "{declared}");
    }
    // An endpoint host names its provider for an id-like declared name…
    assert_eq!(
        display_name("ollama.home.lan", Some("http://ollama.home.lan:11434/v1")),
        "Ollama"
    );
    assert_eq!(
        display_name("custom-gateway", Some("https://api.deepseek.com/v1")),
        "DeepSeek"
    );
    // …but a proper multi-word name is already a display name and stays.
    assert_eq!(
        display_name(
            "Z.ai GLM Coding Plan",
            Some("https://api.z.ai/api/coding/paas/v4")
        ),
        "Z.ai GLM Coding Plan"
    );
    assert_eq!(display_name("Corp", None), "Corp");
    assert_eq!(display_name("Contract Gateway", None), "Contract Gateway");
}

#[test]
fn canonical_defaults_are_already_normalised() {
    // Every documented default, in normalised form: an implicit sign-in
    // and a declared `…/v1` base URL must land on the same endpoint.
    for (id, expected) in [
        ("openai", "https://api.openai.com"),
        ("anthropic", "https://api.anthropic.com"),
        ("google", "https://generativelanguage.googleapis.com"),
        ("github-copilot", "https://api.githubcopilot.com"),
        ("openrouter", "https://openrouter.ai/api"),
        ("mistral", "https://api.mistral.ai"),
        ("ollama", "http://127.0.0.1:11434"),
        ("groq", "https://api.groq.com/openai"),
        ("deepseek", "https://api.deepseek.com"),
        ("moonshot-ai", "https://api.moonshot.ai"),
        ("zai", "https://api.z.ai/api/paas"),
        ("xai", "https://api.x.ai"),
        ("hyper", "https://hyper.charm.land"),
        ("hanzo", "https://api.hanzo.ai"),
        ("opencode", "https://opencode.ai/inference/openai"),
        ("opencode-go", "https://opencode.ai/inference/go/openai"),
        ("requesty", "https://router.requesty.ai"),
        ("nvidia", "https://integrate.api.nvidia.com"),
        ("inception", "https://api.inceptionlabs.ai"),
        ("infron", "https://llm.onerouter.pro"),
        ("cline", "https://api.cline.bot/api"),
        ("commandcode", "https://api.commandcode.ai/provider"),
        ("aihubmix", "https://aihubmix.com"),
        ("cherryai", "https://api.cherry-ai.com"),
        ("cherryin", "https://open.cherryin.net"),
        ("siliconflow", "https://api.siliconflow.com"),
        ("together", "https://api.together.ai"),
        ("zai-coding-plan", "https://api.z.ai/api/coding/paas"),
        (
            "zhipuai-coding-plan",
            "https://open.bigmodel.cn/api/coding/paas",
        ),
        (
            "xiaomi-token-plan-sgp",
            "https://token-plan-sgp.xiaomimimo.com",
        ),
        ("lmstudio", "http://localhost:1234"),
        ("metaai", "https://api.meta.ai"),
        ("freebuff", "https://www.codebuff.com/api"),
    ] {
        assert_eq!(canonical_endpoint(id), Some(expected), "{id}");
        assert_eq!(
            normalize_endpoint(expected),
            Some(expected.to_string()),
            "{id} default is not in normalised form"
        );
    }
    // No single default exists for these: tenant-, region- or
    // customer-specific endpoints stay unclaimed rather than guessed.
    for id in ["augment", "tabnine", "rovodev", "kiro", "devin", "bedrock"] {
        assert_eq!(canonical_endpoint(id), None, "{id}");
    }
}

#[test]
fn endpoints_normalise_to_one_identifier() {
    let expected = Some("https://api.openai.com".to_string());
    assert_eq!(normalize_endpoint("https://api.openai.com/v1"), expected);
    assert_eq!(
        normalize_endpoint("https://API.OpenAI.com:443/v1/"),
        expected
    );
    assert_eq!(
        normalize_endpoint("https://api.openai.com/v1/chat/completions"),
        expected
    );
    assert_eq!(
        normalize_endpoint("https://api.openai.com/v1/responses"),
        expected
    );
    assert_eq!(
        normalize_endpoint("https://user:token@api.openai.com/v1?sig=abc"),
        expected,
        "userinfo and query never reach an identifier"
    );
    assert_eq!(
        normalize_endpoint("http://127.0.0.1:11434/v1"),
        Some("http://127.0.0.1:11434".to_string()),
        "the version goes, a non-default port stays"
    );
    assert_eq!(
        normalize_endpoint("http://127.0.0.1:11434/v1"),
        normalize_endpoint("http://127.0.0.1:11434")
    );
    assert_eq!(normalize_endpoint("{env:BASE}/v1"), None);
    assert_eq!(normalize_endpoint("api.openai.com/v1"), None);
    assert_eq!(
        normalize_endpoint(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"
        ),
        Some("https://generativelanguage.googleapis.com".to_string())
    );
    // The version is stripped wherever it trails the path prefix, and
    // only there: Z.ai's coding plan spells its base both ways and is
    // one provider, while the regular API keeps a different prefix
    // before its version and stays a different one.
    assert_eq!(
        normalize_endpoint("https://api.z.ai/api/coding/paas/v4"),
        normalize_endpoint("https://api.z.ai/api/coding/paas")
    );
    assert_eq!(
        normalize_endpoint("https://api.z.ai/api/paas/v4"),
        Some("https://api.z.ai/api/paas".to_string())
    );
    assert_ne!(
        normalize_endpoint("https://api.z.ai/api/coding/paas/v4"),
        normalize_endpoint("https://api.z.ai/api/paas/v4")
    );
    assert_eq!(
        normalize_endpoint("https://openrouter.ai/api/v1/chat/completions"),
        Some("https://openrouter.ai/api".to_string())
    );
    // A segment that merely starts with v is not a version.
    assert_eq!(
        normalize_endpoint("https://example.com/vibe/v1"),
        Some("https://example.com/vibe".to_string())
    );
    assert_eq!(
        normalize_endpoint("https://example.com/vibe"),
        Some("https://example.com/vibe".to_string())
    );
}

/// Loopback is the exact host, not a prefix: a lookalike domain is remote.
#[test]
fn loopback_is_the_exact_host() {
    for yes in [
        "http://127.0.0.1:1234",
        "http://localhost",
        "http://[::1]:8080/v1",
        "https://LocalHost:9000",
    ] {
        assert!(is_loopback(yes), "{yes}");
    }
    for no in [
        "http://127.0.0.1.example.com:1234",
        "http://localhost.internal",
        "https://api.openai.com",
        "http://10.0.0.1:1234",
    ] {
        assert!(!is_loopback(no), "{no}");
    }
}

#[test]
fn two_agents_one_endpoint_group_together() {
    let make = |agent: &str, endpoint: &str| Raw {
        inline_secret: None,
        provider_id: None,
        secret_only: false,
        secret_source: None,
        gptme_merge: false,
        decl: ProviderDeclaration {
            agent: agent.into(),
            name: "gateway".into(),
            endpoint: normalize_endpoint(endpoint),
            auth: ProviderAuth::ApiKey,
            auth_ref: None,
            active: true,
            configured: true,
            enabled: None,
            from_database: false,
            source: Provenance::new("~/.x", None),
            redacted: Vec::new(),
            snippet: String::new(),
            normalised: None,
        },
    };
    let mut findings = Vec::new();
    let decls = dedupe(
        vec![
            make("codex", "https://llm.example.com/v1"),
            make(
                "opencode",
                "https://LLM.example.com:443/v1/chat/completions",
            ),
        ],
        &mut findings,
    );
    let providers = group(decls);
    assert_eq!(providers.len(), 1);
    assert_eq!(providers[0].agents, ["codex", "opencode"]);
    assert_eq!(
        providers[0].endpoint.as_deref(),
        Some("https://llm.example.com")
    );
}

/// Every declaration carries the normalised shape beside its snippet, and a
/// redacted credential field is named, never valued.
#[test]
fn a_declaration_carries_its_normalised_form() {
    let decl = ProviderDeclaration {
        agent: "codex".into(),
        name: "Contract Gateway".into(),
        endpoint: Some("https://api.example.invalid".into()),
        auth: ProviderAuth::EnvKey,
        auth_ref: Some("CONTRACT_API_KEY".into()),
        active: true,
        configured: true,
        enabled: None,
        from_database: false,
        source: Provenance::new("~/.codex/config.toml", Some(2)),
        redacted: vec!["apiKey".into()],
        snippet: "api_key = \"⟨redacted⟩\"".into(),
        normalised: None,
    };
    let mut findings = Vec::new();
    let decls = dedupe(
        vec![Raw {
            inline_secret: None,
            provider_id: None,
            secret_only: false,
            secret_source: None,
            gptme_merge: false,
            decl,
        }],
        &mut findings,
    );
    let normalised = decls[0].normalised.as_deref().expect("the normalised form");
    let parsed: serde_json::Value = serde_json::from_str(normalised).expect("valid JSON");
    assert_eq!(
        parsed["Contract Gateway"]["endpoint"],
        "https://api.example.invalid"
    );
    assert_eq!(parsed["Contract Gateway"]["auth"], "env_key");
    assert_eq!(parsed["Contract Gateway"]["auth_ref"], "CONTRACT_API_KEY");
    assert_eq!(parsed["Contract Gateway"]["redacted"][0], "apiKey");
}

/// Two declarations of one provider id merge into one row: the first
/// declaration keeps its endpoint (gptme's local override, then its config,
/// are read before the base file and the credentials store), and a later one
/// only fills fields it left unknown.
#[test]
fn the_first_declaration_keeps_the_endpoint_when_ids_match() {
    let make = |endpoint: &str, auth: ProviderAuth| Raw {
        inline_secret: None,
        provider_id: Some("gw".into()),
        secret_only: false,
        secret_source: None,
        gptme_merge: true,
        decl: ProviderDeclaration {
            agent: "gptme".into(),
            name: "Gateway".into(),
            endpoint: Some(endpoint.into()),
            auth,
            auth_ref: None,
            active: false,
            configured: true,
            enabled: None,
            from_database: false,
            source: Provenance::new("~/.config/gptme/config.local.toml", Some(1)),
            redacted: Vec::new(),
            snippet: String::new(),
            normalised: None,
        },
    };
    let mut findings = Vec::new();
    let merged = dedupe(
        vec![
            make("https://local.example", ProviderAuth::Unknown),
            make("https://base.example", ProviderAuth::EnvKey),
        ],
        &mut findings,
    );
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].endpoint.as_deref(), Some("https://local.example"));
    assert_eq!(merged[0].auth, ProviderAuth::EnvKey);
}

#[test]
fn a_credential_template_is_not_a_plaintext_secret() {
    assert_eq!(
        classify_credential("{env:OPENAI_API_KEY}"),
        (ProviderAuth::EnvKey, Some("OPENAI_API_KEY".into()), false)
    );
    assert_eq!(
        classify_credential("${OPENAI_API_KEY}"),
        (ProviderAuth::EnvKey, Some("OPENAI_API_KEY".into()), false)
    );
    assert_eq!(
        classify_credential("sk-live-1234567890"),
        (ProviderAuth::ApiKey, None, true)
    );
}

/// The redaction invariant: a fixture token appears nowhere in what a
/// reader publishes — not the snippet, not a field, not a finding.
#[test]
fn an_inline_provider_key_never_reaches_output() {
    let raw = r#"{"provider":{"gw":{"name":"GW","options":{"baseURL":"https://gw.example.com/v1","apiKey":"sk-fixture-token-99887766"},"models":{"m1":{}}}}}"#;
    let doc = jsonc::parse_jsonc(raw).unwrap();
    let decls = read_opencode_map(
        "opencode",
        &doc,
        raw,
        std::path::Path::new("/x/opencode.json"),
        "~/opencode.json",
        &BTreeMap::new(),
        None,
    )
    .unwrap();
    let mut findings = Vec::new();
    let merged = dedupe(decls, &mut findings);
    let text = serde_json::to_string(&merged).unwrap() + &serde_json::to_string(&findings).unwrap();
    assert!(!text.contains("sk-fixture-token-99887766"), "{text}");
    assert!(text.contains(secrets::REDACTED));
    assert!(
        findings
            .iter()
            .any(|f| f.kind == FindingKind::SecretInPlaintext)
    );
}

/// An auth-store-only provider (no entry in the config's `provider` map)
/// is sourced from the auth store: provenance names auth.json, and the
/// snippet is the entry with every value redacted — never a `model` line
/// of the config. A provider present in both keeps its config declaration.
#[test]
fn opencode_auth_store_declarations_point_at_the_auth_store() {
    let auth_path = std::env::temp_dir().join(format!(
        "atb-opencode-auth-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or_default()
    ));
    std::fs::write(
            &auth_path,
            "{\n  \"hyper\": {\n    \"type\": \"api\",\n    \"key\": \"sk-hyper-fixture-secret-777\"\n  }\n}\n",
        )
        .unwrap();
    let raw = r#"{"provider":{"infron":{"name":"Infron","options":{"baseURL":"https://llm.onerouter.pro/v1"}}},"model":"infron/m1"}"#;
    let doc = jsonc::parse_jsonc(raw).unwrap();
    let auth_types = auth_store_types(Some(&auth_path));
    let decls = read_opencode_map(
        "opencode",
        &doc,
        raw,
        std::path::Path::new("/x/opencode.json"),
        "~/opencode.json",
        &auth_types,
        Some(&auth_path),
    )
    .unwrap();
    let infron = decls
        .iter()
        .find(|d| d.decl.name == "Infron")
        .expect("infron from the config map");
    // Declared in the config, so the auth store must not clone it.
    assert_eq!(decls.len(), 2);
    assert_eq!(infron.decl.source.line, Some(1));
    assert!(infron.decl.snippet.contains("\"infron\""));
    assert!(infron.decl.configured);
    let hyper = decls
        .iter()
        .find(|d| d.decl.name == "Charm Hyper")
        .expect("hyper from the auth store only");
    assert_eq!(
        hyper.decl.endpoint.as_deref(),
        Some("https://hyper.charm.land")
    );
    // The source is the auth store, not the config.
    assert_eq!(
        hyper.decl.source.file,
        crate::paths::display(&auth_path),
        "source file"
    );
    assert_eq!(hyper.decl.source.line, Some(2));
    // Auth-store only: the sign-in is configuration, so the row is
    // configured; the model selection names another provider, so it is not
    // active.
    assert!(hyper.decl.configured);
    assert!(!hyper.decl.active);
    // The value is redacted; the type survives.
    assert!(hyper.decl.snippet.contains(secrets::REDACTED));
    assert!(!hyper.decl.snippet.contains("sk-hyper-fixture-secret-777"));
    assert!(hyper.decl.snippet.contains("\"api\""));
    std::fs::remove_file(&auth_path).ok();
}
#[test]
fn codex_custom_provider_and_selection_read() {
    let raw = "model_provider = \"corp\"\nmodel = \"corp-1\"\n\n[model_providers.corp]\nname = \"Corp\"\nbase_url = \"https://llm.corp.example/v1/\"\nwire_api = \"chat\"\nenv_key = \"CORP_KEY\"\n";
    let decls = read_codex(
        "codex",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/config.toml",
        None,
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    let decl = &decls[0].decl;
    assert_eq!(decl.endpoint.as_deref(), Some("https://llm.corp.example"));
    assert_eq!(decl.auth, ProviderAuth::EnvKey);
    assert_eq!(decl.auth_ref.as_deref(), Some("CORP_KEY"));
    assert!(decl.active);
}

/// Current Goose configs name the selected provider with `active_provider`;
/// older configs use the flat `GOOSE_PROVIDER` key. Both must mark the active
/// provider, and `active_provider` wins when both are present.
#[test]
fn goose_active_provider_reads_the_current_and_legacy_keys() {
    let current = "active_provider: inception\nproviders:\n  inception:\n    enabled: true\n  openrouter:\n    enabled: true\n";
    let doc: Value = serde_yaml_ng::from_str(current).expect("yaml");
    let decls = read_goose(
        "goose",
        &doc,
        current,
        std::path::Path::new("/x/config.yaml"),
        "~/.config/goose/config.yaml",
    )
    .expect("goose reads");
    let active: Vec<&str> = decls
        .iter()
        .filter(|d| d.decl.active)
        .map(|d| d.decl.name.as_str())
        .collect();
    assert_eq!(active, ["Inception"]);

    let legacy = "GOOSE_PROVIDER: openrouter\n";
    let doc: Value = serde_yaml_ng::from_str(legacy).expect("yaml");
    let decls = read_goose(
        "goose",
        &doc,
        legacy,
        std::path::Path::new("/x/config.yaml"),
        "~/.config/goose/config.yaml",
    )
    .expect("goose reads");
    let active: Vec<&str> = decls
        .iter()
        .filter(|d| d.decl.active)
        .map(|d| d.decl.name.as_str())
        .collect();
    assert_eq!(active, ["OpenRouter"]);

    // When both keys are present, `active_provider` wins over the legacy key.
    let both = "active_provider: inception\nGOOSE_PROVIDER: openrouter\nproviders:\n  inception:\n    enabled: true\n  openrouter:\n    enabled: true\n";
    let doc: Value = serde_yaml_ng::from_str(both).expect("yaml");
    let decls = read_goose(
        "goose",
        &doc,
        both,
        std::path::Path::new("/x/config.yaml"),
        "~/.config/goose/config.yaml",
    )
    .expect("goose reads");
    let active: Vec<&str> = decls
        .iter()
        .filter(|d| d.decl.active)
        .map(|d| d.decl.name.as_str())
        .collect();
    assert_eq!(active, ["Inception"]);

    // An empty `active_provider` is unset, not a selection that hides the
    // legacy key.
    let empty_current = "active_provider: \"\"\nGOOSE_PROVIDER: openrouter\n";
    let doc: Value = serde_yaml_ng::from_str(empty_current).expect("yaml");
    let decls = read_goose(
        "goose",
        &doc,
        empty_current,
        std::path::Path::new("/x/config.yaml"),
        "~/.config/goose/config.yaml",
    )
    .expect("goose reads");
    let active: Vec<&str> = decls
        .iter()
        .filter(|d| d.decl.active)
        .map(|d| d.decl.name.as_str())
        .collect();
    assert_eq!(active, ["OpenRouter"]);

    // The file's spelling need not byte-match the providers map key; only the
    // provider identity does.
    let mixed_case = "active_provider: Inception\nproviders:\n  inception:\n    enabled: true\n";
    let doc: Value = serde_yaml_ng::from_str(mixed_case).expect("yaml");
    let decls = read_goose(
        "goose",
        &doc,
        mixed_case,
        std::path::Path::new("/x/config.yaml"),
        "~/.config/goose/config.yaml",
    )
    .expect("goose reads");
    let active: Vec<&str> = decls
        .iter()
        .filter(|d| d.decl.active)
        .map(|d| d.decl.name.as_str())
        .collect();
    assert_eq!(active, ["Inception"]);

    // A providers id may carry a separator a <PROVIDER>_HOST key cannot (the
    // parser keeps only alphanumerics there); the two still resolve to the
    // same squashed identity, so the endpoint lands.
    let mixed_spelling = "providers:\n  my-provider:\n    enabled: true\nMYPROVIDER_HOST: https://custom.example/v1\n";
    let doc: Value = serde_yaml_ng::from_str(mixed_spelling).expect("yaml");
    let decls = read_goose(
        "goose",
        &doc,
        mixed_spelling,
        std::path::Path::new("/x/config.yaml"),
        "~/.config/goose/config.yaml",
    )
    .expect("goose reads");
    assert!(
        decls
            .iter()
            .any(|d| d.decl.endpoint == normalize_endpoint("https://custom.example/v1")),
        "the host endpoint is found despite the spelling mismatch"
    );
}

/// Goose's `active_provider` may name a custom provider defined in
/// `custom_providers/*.json` rather than an entry in `providers:`. That custom
/// row is the active one, and the config does not declare a second row for the
/// same identity.
#[test]
fn goose_active_provider_can_name_a_custom_provider() {
    let dir =
        std::env::temp_dir().join(format!("atb-providers-goose-custom-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let custom = dir.join("custom_providers");
    std::fs::create_dir_all(&custom).unwrap();
    std::fs::write(
        custom.join("inception.json"),
        "{\"name\":\"inception\",\"display_name\":\"Inception\",\"base_url\":\"https://inception.example/v1\"}\n",
    )
    .unwrap();
    let config = dir.join("config.yaml");
    let raw = "active_provider: inception\nproviders:\n  openrouter:\n    enabled: true\n";
    let doc: Value = serde_yaml_ng::from_str(raw).expect("yaml");
    let decls = read_goose("goose", &doc, raw, &config, "~/.config/goose/config.yaml")
        .expect("goose reads");
    std::fs::remove_dir_all(&dir).unwrap();

    let active: Vec<&str> = decls
        .iter()
        .filter(|d| d.decl.active)
        .map(|d| d.decl.name.as_str())
        .collect();
    assert_eq!(active, ["Inception"]);
    let inception = decls
        .iter()
        .find(|d| d.decl.name == "Inception")
        .expect("the custom provider row");
    assert!(inception.decl.active);
    assert_eq!(
        inception.decl.endpoint.as_deref(),
        normalize_endpoint("https://inception.example/v1").as_deref()
    );
    assert!(
        decls
            .iter()
            .filter(|d| d.decl.name.eq_ignore_ascii_case("inception"))
            .count()
            == 1,
        "one row for the custom provider identity"
    );
}

#[test]
fn vibe_marks_the_active_provider_from_its_model() {
    let raw = "active_model = \"m1\"\n\n[[providers]]\nname = \"mistral\"\napi_base = \"https://api.mistral.ai/v1\"\napi_key_env_var = \"MISTRAL_API_KEY\"\napi_style = \"openai\"\n\n[[models]]\nname = \"m1\"\nprovider = \"mistral\"\n";
    let decls = read_vibe(
        "vibe",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    assert_eq!(
        decls[0].decl.endpoint.as_deref(),
        Some("https://api.mistral.ai")
    );
    assert_eq!(decls[0].decl.auth_ref.as_deref(), Some("MISTRAL_API_KEY"));
    assert!(decls[0].decl.active);
}

#[test]
fn vibe_active_model_matches_an_alias() {
    // The picker stores the alias, not the model's own name.
    let raw = "active_model = \"mistral-medium\"\n\n[[providers]]\nname = \"mistral\"\napi_base = \"https://api.mistral.ai/v1\"\n\n[[providers]]\nname = \"llamacpp\"\napi_base = \"http://127.0.0.1:8080/v1\"\n\n[[models]]\nname = \"mistral-vibe-cli-latest\"\nprovider = \"mistral\"\nalias = \"mistral-medium\"\n";
    let decls = read_vibe(
        "vibe",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/config.toml",
    )
    .unwrap();
    let active: Vec<&str> = decls
        .iter()
        .filter(|d| d.decl.active)
        .map(|d| d.decl.name.as_str())
        .collect();
    assert_eq!(active, ["Mistral"], "{:?}", decls.len());
}

#[test]
fn gptme_env_key_and_selection_read() {
    let raw = "[env]\nOPENROUTER_API_KEY = \"sk-or-fixture-token-99887766\"\nMODEL = \"openrouter/deepseek/deepseek-v4.1-flash\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.local.toml"),
        "~/.config/gptme/config.local.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    let decl = &decls[0].decl;
    assert_eq!(decl.name, "OpenRouter");
    assert_eq!(decl.endpoint.as_deref(), Some("https://openrouter.ai/api"));
    assert_eq!(decl.auth, ProviderAuth::ApiKey);
    assert!(decl.active);
    assert_eq!(decl.source.line, Some(2));
    assert_eq!(
        decls[0].inline_secret.as_deref(),
        Some("env.OPENROUTER_API_KEY")
    );
    let mut findings = Vec::new();
    let merged = dedupe(decls, &mut findings);
    let text = serde_json::to_string(&merged).unwrap() + &serde_json::to_string(&findings).unwrap();
    assert!(!text.contains("sk-or-fixture-token-99887766"), "{text}");
    assert!(text.contains(secrets::REDACTED));
    assert!(
        findings
            .iter()
            .any(|f| f.kind == FindingKind::SecretInPlaintext)
    );
}

#[test]
fn gptme_models_default_marks_a_custom_provider_active() {
    let raw = "[models]\ndefault = \"vllm-local/llama3.1-8b\"\n\n[[providers]]\nname = \"vllm-local\"\nbase_url = \"http://localhost:8000/v1\"\napi_key_env = \"VLLM_API_KEY\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    let decl = &decls[0].decl;
    assert_eq!(decl.endpoint.as_deref(), Some("http://localhost:8000"));
    assert_eq!(decl.auth, ProviderAuth::EnvKey);
    assert_eq!(decl.auth_ref.as_deref(), Some("VLLM_API_KEY"));
    assert!(decl.active);
}

#[test]
fn gptme_selection_alone_names_the_provider() {
    let raw = "[models]\ndefault = \"openrouter/openrouter/free\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    let decl = &decls[0].decl;
    assert_eq!(decl.name, "OpenRouter");
    assert_eq!(decl.endpoint.as_deref(), Some("https://openrouter.ai/api"));
    assert_eq!(decl.auth, ProviderAuth::Unknown);
    assert!(decl.active);
}

/// gptme does not expand a `${VAR}` reference in `[env]`, so the reader must
/// not report it as an environment reference.
#[test]
fn gptme_dollar_reference_is_not_expanded() {
    let raw = "[env]\nOPENROUTER_API_KEY = \"${OPENROUTER_API_KEY}\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.local.toml"),
        "~/.config/gptme/config.local.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.auth, ProviderAuth::Unknown);
    assert_eq!(decls[0].decl.auth_ref, None);
    assert!(decls[0].inline_secret.is_none());
}

fn gptme_config(raw: &str, file: &str) -> GptmeConfig {
    GptmeConfig {
        raw: raw.to_string(),
        path: std::path::PathBuf::from(format!("/x/{file}")),
        display: format!("~/.config/gptme/{file}"),
        agent: "gptme".to_string(),
        label: "gptme".to_string(),
    }
}

/// `[models].default` is ranked above `[env].MODEL` across the merged files,
/// not per file: a default in `config.toml` beats a `MODEL` in
/// `config.local.toml`, and only one provider is active.
#[test]
fn gptme_merged_files_rank_default_above_model() {
    let local = gptme_config(
        "[env]\nMODEL = \"vllm-local/llama3.1-8b\"\n",
        "config.local.toml",
    );
    let base = gptme_config(
        "[models]\ndefault = \"openrouter/openrouter/free\"\n\n[[providers]]\nname = \"vllm-local\"\nbase_url = \"http://localhost:8000/v1\"\n",
        "config.toml",
    );
    let decls = read_gptme_configs("gptme", &[local, base]).unwrap();
    let active: Vec<&str> = decls
        .iter()
        .filter(|decl| decl.decl.active)
        .map(|decl| decl.decl.name.as_str())
        .collect();
    assert_eq!(active, ["OpenRouter"], "{decls:#?}");
}

/// `local/` selected in `config.local.toml` joins the base URL and key from
/// `config.toml`, with no extra OpenAI row.
#[test]
fn gptme_local_selection_reads_sibling_env() {
    let local = gptme_config(
        "[env]\nMODEL = \"local/llama3.2:1b\"\n",
        "config.local.toml",
    );
    let base = gptme_config(
        "[env]\nOPENAI_BASE_URL = \"http://127.0.0.1:11434/v1\"\nOPENAI_API_KEY = \"ollama\"\n",
        "config.toml",
    );
    let decls = read_gptme_configs("gptme", &[local, base]).unwrap();
    assert_eq!(decls.len(), 1, "{decls:#?}");
    assert_eq!(
        decls[0].decl.endpoint.as_deref(),
        Some("http://127.0.0.1:11434")
    );
    assert_eq!(
        decls[0].decl.source.file,
        "~/.config/gptme/config.local.toml"
    );
}

/// A plaintext key for a custom provider, written in the sibling gptme file,
/// is found and the finding names the file that holds it.
#[test]
fn gptme_sibling_env_key_literal_is_flagged() {
    let local = gptme_config(
        "[env]\nVLLM_API_KEY = \"sk-or-fixture-token-99887766\"\n",
        "config.local.toml",
    );
    let base = gptme_config(
        "[[providers]]\nname = \"vllm\"\nbase_url = \"https://vllm.example/v1\"\napi_key_env = \"VLLM_API_KEY\"\n",
        "config.toml",
    );
    let decls = read_gptme_configs("gptme", &[local, base]).unwrap();
    assert_eq!(decls.len(), 1, "{decls:#?}");
    let mut findings = Vec::new();
    let merged = dedupe(decls, &mut findings);
    let text = serde_json::to_string(&merged).unwrap() + &serde_json::to_string(&findings).unwrap();
    assert!(!text.contains("sk-or-fixture-token-99887766"), "{text}");
    let finding = findings
        .iter()
        .find(|f| f.kind == FindingKind::SecretInPlaintext)
        .expect("the sibling key is flagged");
    assert_eq!(finding.evidence.file, "~/.config/gptme/config.local.toml");
}

/// An `opencode-go` selection keeps the OpenCode Go name in the grouped list,
/// not the plain OpenCode host name.
#[test]
fn gptme_opencode_go_keeps_its_group_name() {
    assert_eq!(
        display_name("gw", Some("https://opencode.ai/inference/go/openai")),
        "OpenCode Go"
    );
    assert_eq!(
        display_name("gw", Some("https://opencode.ai/inference/google")),
        "OpenCode",
        "a longer path segment is not the Go subscription"
    );
    let raw = "[models]\ndefault = \"opencode-go/deepseek-v4.1-flash\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    let mut findings = Vec::new();
    let merged = dedupe(decls, &mut findings);
    let providers = group(merged);
    assert_eq!(providers.len(), 1);
    assert_eq!(providers[0].name, "OpenCode Go");
    assert_eq!(
        providers[0].endpoint.as_deref(),
        Some("https://opencode.ai/inference/go/openai")
    );
}

/// An empty override is not a value: the base file's key is still read.
#[test]
fn gptme_empty_local_value_does_not_hide_the_base_key() {
    let local = gptme_config("[env]\nOPENROUTER_API_KEY = \"\"\n", "config.local.toml");
    let base = gptme_config(
        "[env]\nOPENROUTER_API_KEY = \"sk-or-fixture-token-99887766\"\n",
        "config.toml",
    );
    let decls = read_gptme_configs("gptme", &[local, base]).unwrap();
    assert_eq!(decls.len(), 1, "{decls:#?}");
    assert_eq!(decls[0].decl.name, "OpenRouter");
    assert_eq!(decls[0].decl.source.file, "~/.config/gptme/config.toml");
}

/// A selection with no `/model` names the provider alone.
#[test]
fn gptme_provider_only_selection_names_the_provider() {
    let raw = "[models]\ndefault = \"openrouter\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.name, "OpenRouter");
    assert_eq!(
        decls[0].decl.endpoint.as_deref(),
        Some("https://openrouter.ai/api")
    );
    assert_eq!(decls[0].decl.auth, ProviderAuth::Unknown);
    assert!(decls[0].decl.active);
}

/// `[models].default` beats `[env].MODEL` in the same file, and `GPTME_MODEL`
/// is the fallback when neither is set.
#[test]
fn gptme_model_selection_precedence() {
    let raw = "[models]\ndefault = \"openrouter/x\"\n\n[env]\nMODEL = \"groq/y\"\nOPENROUTER_API_KEY = \"sk-or-fixture-token-99887766\"\nGROQ_API_KEY = \"gsk-fixture-token-99887766\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    let active: Vec<&str> = decls
        .iter()
        .filter(|decl| decl.decl.active)
        .map(|decl| decl.decl.name.as_str())
        .collect();
    assert_eq!(active, ["OpenRouter"], "{decls:#?}");
}

/// `[env]` reads only the bare name: `GPTME_MODEL` is a shell alias, so a
/// value written there selects nothing.
#[test]
fn gptme_env_gptme_model_is_ignored() {
    let raw = "[env]\nGPTME_MODEL = \"groq/y\"\nGROQ_API_KEY = \"gsk-fixture-token-99887766\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1, "{decls:#?}");
    assert!(!decls[0].decl.active, "{decls:#?}");
}

/// gptme merges `[[providers]]` entries with the same name field by field:
/// the local base URL and the base file's key variable both apply, and the
/// base file's literal key is still redacted and flagged.
#[test]
fn gptme_custom_fields_merge_across_files() {
    let local = gptme_config(
        "[[providers]]\nname = \"acme\"\nbase_url = \"http://localhost:9000/v1\"\n",
        "config.local.toml",
    );
    let base = gptme_config(
        "[[providers]]\nname = \"acme\"\napi_key_env = \"ACME_KEY\"\n\n[env]\nACME_KEY = \"sk-fixture-token-99887766\"\n",
        "config.toml",
    );
    let decls = read_gptme_configs("gptme", &[local, base]).unwrap();
    assert_eq!(decls.len(), 1, "{decls:#?}");
    assert_eq!(
        decls[0].decl.endpoint.as_deref(),
        Some("http://localhost:9000")
    );
    assert_eq!(decls[0].decl.auth, ProviderAuth::ApiKey);
    assert_eq!(
        decls[0].decl.source.file,
        "~/.config/gptme/config.local.toml"
    );
    let mut findings = Vec::new();
    let merged = dedupe(decls, &mut findings);
    let text = serde_json::to_string(&merged).unwrap() + &serde_json::to_string(&findings).unwrap();
    assert!(!text.contains("sk-fixture-token-99887766"), "{text}");
}

/// An empty `api_key_env` in the local file clears the base one: gptme merges
/// entries field by field, so the empty value is not "unset".
#[test]
fn gptme_empty_local_key_env_clears_the_base_one() {
    let local = gptme_config(
        "[[providers]]\nname = \"acme\"\napi_key_env = \"\"\n",
        "config.local.toml",
    );
    let base = gptme_config(
        "[[providers]]\nname = \"acme\"\nbase_url = \"https://acme.example/v1\"\napi_key_env = \"BASE_ONLY_KEY\"\n",
        "config.toml",
    );
    let decls = read_gptme_configs("gptme", &[local, base]).unwrap();
    assert_eq!(decls.len(), 1, "{decls:#?}");
    assert_eq!(decls[0].decl.auth, ProviderAuth::Unknown);
    assert_eq!(decls[0].decl.auth_ref, None);
}

/// A key in a same-name base entry is part of the merged provider, so it is
/// still flagged even though the local entry declared the name first.
#[test]
fn gptme_duplicate_provider_key_is_still_flagged() {
    let local = gptme_config(
        "[[providers]]\nname = \"acme\"\nbase_url = \"https://acme.example/v1\"\n",
        "config.local.toml",
    );
    let base = gptme_config(
        "[[providers]]\nname = \"acme\"\napi_key = \"sk-fixture-token-99887766\"\n",
        "config.toml",
    );
    let decls = read_gptme_configs("gptme", &[local, base]).unwrap();
    assert_eq!(decls.len(), 1, "{decls:#?}");
    assert_eq!(decls[0].inline_secret.as_deref(), Some("api_key"));
    let mut findings = Vec::new();
    let merged = dedupe(decls, &mut findings);
    let text = serde_json::to_string(&merged).unwrap() + &serde_json::to_string(&findings).unwrap();
    assert!(!text.contains("sk-fixture-token-99887766"), "{text}");
    let finding = findings
        .iter()
        .find(|finding| finding.kind == FindingKind::SecretInPlaintext)
        .expect("the base entry's key is flagged");
    assert_eq!(finding.evidence.file, "~/.config/gptme/config.toml");
}

/// A `providers` value that is not an array of tables is a shape error, not
/// an empty provider list.
#[test]
fn gptme_non_list_providers_is_a_shape_error() {
    let err = read_gptme(
        "gptme",
        "[providers]\nacme = 1\n",
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap_err();
    let shape = matches!(&err, ReadErr::Shape(_));
    assert!(shape, "{err:?}");
}

/// A custom provider with no key fields still reads gptme's implicit
/// `<NAME>_API_KEY` from `[env]`; with nothing set it stays unknown.
#[test]
fn gptme_implicit_provider_key_env_is_read() {
    let raw = "[[providers]]\nname = \"acme\"\nbase_url = \"https://acme.example/v1\"\n\n[env]\nACME_API_KEY = \"sk-fixture-token-99887766\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1, "{decls:#?}");
    assert_eq!(decls[0].inline_secret.as_deref(), Some("env.ACME_API_KEY"));

    let bare = "[[providers]]\nname = \"acme\"\nbase_url = \"https://acme.example/v1\"\n";
    let decls = read_gptme(
        "gptme",
        bare,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls[0].decl.auth, ProviderAuth::Unknown);
}

/// `[env]` does not expand a `{env:VAR}` template, so it is not a reference.
#[test]
fn gptme_env_template_is_not_a_reference() {
    let raw = "[env]\nOPENROUTER_API_KEY = \"{env:OPENROUTER_API_KEY}\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.auth, ProviderAuth::Unknown);
    assert_eq!(decls[0].decl.auth_ref, None);
    assert!(decls[0].inline_secret.is_none());

    let inline = "[[providers]]\nname = \"acme\"\nbase_url = \"https://acme.example/v1\"\napi_key = \"{env:ACME_KEY}\"\n";
    let decls = read_gptme(
        "gptme",
        inline,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls[0].decl.auth, ProviderAuth::Unknown);
    assert_eq!(decls[0].decl.auth_ref, None);
    assert!(decls[0].inline_secret.is_none());
}

/// `config.runtime.toml` is the lowest layer: a key only it sets is read,
/// and the same key in a higher file wins.
#[test]
fn gptme_runtime_defaults_are_the_lowest_layer() {
    let local = gptme_config(
        "[env]\nOPENROUTER_API_KEY = \"sk-or-fixture-token-99887766\"\n",
        "config.local.toml",
    );
    let base = gptme_config(
        "[env]\nOPENROUTER_API_KEY = \"main-value\"\n",
        "config.toml",
    );
    let runtime = gptme_config(
        "[env]\nOPENROUTER_API_KEY = \"runtime-value\"\nAZURE_OPENAI_API_KEY = \"az-fixture-key-99887766\"\n",
        "config.runtime.toml",
    );
    let decls = read_gptme_configs("gptme", &[local, base, runtime]).unwrap();
    let openrouter = decls
        .iter()
        .find(|decl| decl.decl.name == "OpenRouter")
        .expect("the OpenRouter row");
    assert_eq!(
        openrouter.decl.source.file,
        "~/.config/gptme/config.local.toml"
    );
    let azure = decls
        .iter()
        .find(|decl| decl.decl.name == "Azure OpenAI")
        .expect("the runtime-only Azure row");
    assert_eq!(
        azure.decl.source.file,
        "~/.config/gptme/config.runtime.toml"
    );
}

/// One env var literal named by a custom provider and a built-in is one
/// plaintext finding: the same line of the same file is the same evidence.
#[test]
fn a_shared_env_key_is_one_finding() {
    let raw = "[[providers]]\nname = \"acme\"\nbase_url = \"https://acme.example/v1\"\napi_key_env = \"GROQ_API_KEY\"\n\n[env]\nGROQ_API_KEY = \"gsk-fixture-token-99887766\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 2, "the custom and built-in rows: {decls:#?}");
    let mut findings = Vec::new();
    dedupe(decls, &mut findings);
    assert_eq!(
        findings
            .iter()
            .filter(|finding| finding.kind == FindingKind::SecretInPlaintext)
            .count(),
        1,
        "{findings:#?}"
    );
}

/// Azure OpenAI and the gptme cloud have no fixed endpoint: each takes the
/// URL from its own `[env]` key.
#[test]
fn gptme_env_endpoints_fill_azure_and_cloud_rows() {
    let raw = "[env]\nAZURE_OPENAI_API_KEY = \"az-fixture-key-99887766\"\nAZURE_OPENAI_ENDPOINT = \"https://res.openai.azure.com/\"\nGPTME_CLOUD_API_KEY = \"gm-fixture-key-99887766\"\nGPTME_CLOUD_BASE_URL = \"https://cloud.gptme.example\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    let find = |name: &str| {
        decls
            .iter()
            .find(|decl| decl.decl.name == name)
            .unwrap_or_else(|| panic!("{name}: {decls:#?}"))
    };
    assert_eq!(
        find("Azure OpenAI").decl.endpoint.as_deref(),
        Some("https://res.openai.azure.com")
    );
    assert_eq!(
        find("gptme").decl.endpoint.as_deref(),
        Some("https://cloud.gptme.example")
    );
}

/// A selection matches a declaration without regard to case.
#[test]
fn gptme_selection_matches_case_insensitively() {
    let raw =
        "[env]\nMODEL = \"OpenRouter/x\"\nOPENROUTER_API_KEY = \"sk-or-fixture-token-99887766\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.name, "OpenRouter");
    assert!(decls[0].decl.active);
}

/// A `[[providers]]` entry shadowed by a built-in emits no row, but a key
/// written in it still raises the plaintext-credential finding.
#[test]
fn gptme_shadowed_entry_still_flags_a_plaintext_key() {
    let raw = "[[providers]]\nname = \"groq\"\nbase_url = \"https://gw.example/v1\"\napi_key = \"sk-fixture-token-99887766\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.local.toml"),
        "~/.config/gptme/config.local.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1, "only the secret-only item");
    assert!(decls[0].secret_only);
    assert_eq!(decls[0].inline_secret.as_deref(), Some("api_key"));
    let mut findings = Vec::new();
    let merged = dedupe(decls, &mut findings);
    assert!(merged.is_empty(), "no row for a shadowed entry");
    assert!(
        findings
            .iter()
            .any(|f| f.kind == FindingKind::SecretInPlaintext)
    );
}

/// A `config.local.toml` entry with the same id overrides the base URL of
/// the custom provider declared in `config.toml`: one row, local endpoint.
#[test]
fn gptme_local_override_keeps_one_row_and_local_endpoint() {
    let local = read_gptme(
        "gptme",
        "[[providers]]\nname = \"vllm-local\"\nbase_url = \"http://localhost:8000/v1\"\n",
        std::path::Path::new("/x/config.local.toml"),
        "~/.config/gptme/config.local.toml",
    )
    .unwrap();
    let base = read_gptme(
        "gptme",
        "[[providers]]\nname = \"vllm-local\"\nbase_url = \"https://old.example/v1\"\n",
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    let mut findings = Vec::new();
    let merged = dedupe(local.into_iter().chain(base).collect(), &mut findings);
    assert_eq!(merged.len(), 1, "{merged:#?}");
    assert_eq!(merged[0].endpoint.as_deref(), Some("http://localhost:8000"));
    assert_eq!(merged[0].source.file, "~/.config/gptme/config.local.toml");
}

/// `local/` and custom providers that use `OPENAI_API_KEY` do not also get
/// an inactive OpenAI row for the same key.
#[test]
fn gptme_local_key_does_not_add_an_openai_row() {
    let raw = "[env]\nMODEL = \"local/llama3.2:1b\"\nOPENAI_API_KEY = \"ollama\"\nOPENAI_BASE_URL = \"http://127.0.0.1:11434/v1\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.local.toml"),
        "~/.config/gptme/config.local.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1, "{decls:#?}");
    assert_eq!(
        decls[0].decl.endpoint.as_deref(),
        Some("http://127.0.0.1:11434")
    );

    let custom = "[[providers]]\nname = \"acme\"\nbase_url = \"https://acme.example/v1\"\napi_key_env = \"OPENAI_API_KEY\"\n[env]\nOPENAI_API_KEY = \"acme-key\"\n";
    let decls = read_gptme(
        "gptme",
        custom,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1, "{decls:#?}");
    assert_eq!(decls[0].decl.name, "Acme");
}

/// A custom provider declared in `config.toml` but selected from
/// `config.local.toml` is one row: the selection joins the declaration, and
/// the declaration's endpoint, auth and display name survive.
#[test]
fn gptme_selection_in_local_merges_with_base_declaration() {
    let local = read_gptme(
        "gptme",
        "[env]\nMODEL = \"vllm-local/llama3.1-8b\"\n",
        std::path::Path::new("/x/config.local.toml"),
        "~/.config/gptme/config.local.toml",
    )
    .unwrap();
    let base = read_gptme(
        "gptme",
        "[[providers]]\nname = \"vllm-local\"\nbase_url = \"http://localhost:8000/v1\"\napi_key_env = \"VLLM_API_KEY\"\n",
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    let mut findings = Vec::new();
    let merged = dedupe(local.into_iter().chain(base).collect(), &mut findings);
    assert_eq!(merged.len(), 1, "{merged:#?}");
    let decl = &merged[0];
    assert!(decl.active);
    assert_eq!(decl.name, "Vllm Local");
    assert_eq!(decl.endpoint.as_deref(), Some("http://localhost:8000"));
    assert_eq!(decl.auth, ProviderAuth::EnvKey);
    assert_eq!(decl.auth_ref.as_deref(), Some("VLLM_API_KEY"));
    assert_eq!(
        decl.source.file, "~/.config/gptme/config.local.toml",
        "the local selection names the source"
    );
}

/// A `local/` selection with `OPENAI_BASE_URL` is a loopback provider with
/// no credential, and is active.
#[test]
fn gptme_local_selection_reads_openai_base_url() {
    let raw =
        "[env]\nMODEL = \"local/llama3.2:1b\"\nOPENAI_BASE_URL = \"http://127.0.0.1:11434/v1\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.local.toml"),
        "~/.config/gptme/config.local.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    let decl = &decls[0].decl;
    assert_eq!(decl.name, "Local");
    assert_eq!(decl.endpoint.as_deref(), Some("http://127.0.0.1:11434"));
    assert_eq!(decl.auth, ProviderAuth::None);
    assert!(decl.active);

    let legacy =
        "[env]\nMODEL = \"local/llama3.2:1b\"\nOPENAI_API_BASE = \"http://127.0.0.1:11434/v1\"\n";
    let decls = read_gptme(
        "gptme",
        legacy,
        std::path::Path::new("/x/config.local.toml"),
        "~/.config/gptme/config.local.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    assert_eq!(
        decls[0].decl.endpoint.as_deref(),
        Some("http://127.0.0.1:11434")
    );
}

/// A key or selection named in a comment or another section never becomes
/// the row's provenance: the parsed item's line does.
#[test]
fn gptme_line_points_at_the_item_not_a_text_match() {
    let raw = "# OPENROUTER_API_KEY placeholder\n# default = \"openrouter/comment\"\n[env]\nOPENROUTER_API_KEY = \"sk-or-fixture-token-99887766\"\n[models]\ndefault = \"openrouter/openrouter/free\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.source.line, Some(4));
    assert!(decls[0].decl.active);
}

#[test]
fn gptme_selection_line_skips_comment_mentions() {
    let raw =
        "# default = \"openrouter/comment\"\n[models]\ndefault = \"openrouter/openrouter/free\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.source.line, Some(3));
}

/// A `[[providers]]` entry named like a built-in is shadowed by the built-in:
/// its base URL is ignored, and with no built-in key it declares nothing.
#[test]
fn gptme_builtin_shadows_a_custom_provider_with_its_name() {
    let raw = "[[providers]]\nname = \"groq\"\nbase_url = \"https://gw.example/v1\"\n\n[env]\nGROQ_API_KEY = \"gsk-fixture-token-99887766\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    let decl = &decls[0].decl;
    assert_eq!(decl.name, "Groq");
    assert_eq!(
        decl.endpoint.as_deref(),
        Some("https://api.groq.com/openai")
    );

    let shadowed_only = "[[providers]]\nname = \"groq\"\nbase_url = \"https://gw.example/v1\"\n";
    assert!(
        read_gptme(
            "gptme",
            shadowed_only,
            std::path::Path::new("/x/config.toml"),
            "~/.config/gptme/config.toml",
        )
        .unwrap()
        .is_empty()
    );
}

/// A custom provider's `api_key_env` is resolved against `[env]`: a literal
/// key there is redacted and raised as a plaintext-secret finding.
#[test]
fn gptme_custom_env_key_literal_is_flagged_and_redacted() {
    let raw = "[[providers]]\nname = \"vllm-local\"\nbase_url = \"https://vllm.example/v1\"\napi_key_env = \"VLLM_API_KEY\"\n\n[env]\nVLLM_API_KEY = \"sk-or-fixture-token-99887766\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.local.toml"),
        "~/.config/gptme/config.local.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    let decl = &decls[0].decl;
    assert_eq!(decl.endpoint.as_deref(), Some("https://vllm.example"));
    assert_eq!(decl.auth, ProviderAuth::ApiKey);
    assert_eq!(decl.redacted, ["env.VLLM_API_KEY"]);
    assert_eq!(decls[0].inline_secret.as_deref(), Some("env.VLLM_API_KEY"));
    let mut findings = Vec::new();
    let merged = dedupe(decls, &mut findings);
    let text = serde_json::to_string(&merged).unwrap() + &serde_json::to_string(&findings).unwrap();
    assert!(!text.contains("sk-or-fixture-token-99887766"), "{text}");
    assert!(
        findings
            .iter()
            .any(|f| f.kind == FindingKind::SecretInPlaintext)
    );
}

/// An inline `api_key` beside `api_key_env` is still a plaintext secret.
#[test]
fn gptme_inline_key_beside_api_key_env_is_still_a_plaintext_secret() {
    let raw = "[[providers]]\nname = \"gw\"\nbase_url = \"https://gw.example/v1\"\napi_key_env = \"GW_KEY\"\napi_key = \"sk-fixture-token-99887766\"\n";
    let decls = read_gptme(
        "gptme",
        raw,
        std::path::Path::new("/x/config.local.toml"),
        "~/.config/gptme/config.local.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.auth, ProviderAuth::EnvKey);
    assert_eq!(decls[0].decl.auth_ref.as_deref(), Some("GW_KEY"));
    assert_eq!(decls[0].inline_secret.as_deref(), Some("api_key"));
}

/// A key stored in `credentials.toml` joins the provider declared in
/// `config.toml` by the same id, even when the provider is custom.
#[test]
fn gptme_stored_credential_joins_the_declared_provider() {
    let base = read_gptme(
        "gptme",
        "[[providers]]\nname = \"vllm-local\"\nbase_url = \"https://vllm.example/v1\"\n",
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    let creds = read_gptme_credentials(
        "gptme",
        "[providers]\nvllm-local = \"sk-fixture-secret-1234567890\"\n",
        std::path::Path::new("/x/credentials.toml"),
        "~/.config/gptme/credentials.toml",
    )
    .unwrap();
    let mut findings = Vec::new();
    let merged = dedupe(base.into_iter().chain(creds).collect(), &mut findings);
    assert_eq!(merged.len(), 1, "{merged:#?}");
    assert_eq!(merged[0].auth, ProviderAuth::ApiKey);
    assert_eq!(merged[0].endpoint.as_deref(), Some("https://vllm.example"));
}

#[test]
fn gptme_credentials_presence_never_shows_the_key() {
    let raw = "[providers]\nopenrouter = \"sk-or-fixture-secret-1234567890\"\n";
    let decls = read_gptme_credentials(
        "gptme",
        raw,
        std::path::Path::new("/x/credentials.toml"),
        "~/.config/gptme/credentials.toml",
    )
    .unwrap();
    assert_eq!(decls.len(), 1);
    let decl = &decls[0].decl;
    assert_eq!(decl.name, "OpenRouter");
    assert_eq!(decl.endpoint.as_deref(), Some("https://openrouter.ai/api"));
    assert_eq!(decl.auth, ProviderAuth::ApiKey);
    assert_eq!(decl.source.line, Some(2));
    let text = serde_json::to_string(&decls[0].decl).unwrap();
    assert!(!text.contains("sk-or-fixture-secret-1234567890"), "{text}");
    assert!(decl.snippet.contains(secrets::REDACTED));
}

/// gptme does not expand a `${VAR}` reference in `[env]`, so the advice
/// must not tell the user to write one there.
#[test]
fn gptme_secret_remediation_points_to_the_credential_store() {
    let text = secrets::secret_remediation(Some("gptme"), "~/.config/gptme/config.local.toml");
    assert!(text.starts_with("Rotate this credential first"));
    assert!(!text.contains("${"), "{text}");
    assert!(text.contains("credentials.toml"), "{text}");
}

fn scratch_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "atb-providers-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

#[test]
fn crush_json_declares_charm_hyper_and_redacts_its_key() {
    let raw = "{\n  \"providers\": {\n    \"hyper\": {\n      \"api_key\": \"sk-hyper-fixture-token-1234567890\",\n      \"oauth\": {\"access_token\": \"eyJ-fixture-oauth-token-1234567890\", \"refresh_token\": \"r1\"}\n    }\n  },\n  \"models\": {\n    \"large\": {\"provider\": \"hyper\", \"model\": \"glm-5.3-flash\"},\n    \"small\": {\"provider\": \"hyper\", \"model\": \"prism-flash\"}\n  }\n}";
    let doc = jsonc::parse_jsonc(raw).expect("fixture parses");
    let decls = read_crush_json(
        "crush",
        &doc,
        raw,
        std::path::Path::new("/x/crush.json"),
        "~/.local/share/crush/crush.json",
    )
    .expect("crush json reads");
    assert_eq!(decls.len(), 1);
    let decl = &decls[0].decl;
    assert_eq!(decl.name, "Charm Hyper");
    assert_eq!(decl.endpoint.as_deref(), Some("https://hyper.charm.land"));
    assert_eq!(decl.auth, ProviderAuth::Oauth);
    assert!(decl.active);
    let text = serde_json::to_string(decl).expect("serialise");
    assert!(
        !text.contains("sk-hyper-fixture-token-1234567890"),
        "{text}"
    );
    assert!(
        !text.contains("eyJ-fixture-oauth-token-1234567890"),
        "{text}"
    );
    assert!(decls[0].inline_secret.is_some());
}

#[test]
fn crush_reads_providers_from_its_session_database() {
    let dir = scratch_dir("crush");
    let db = dir.join("crush.db");
    let conn = rusqlite::Connection::open(&db).expect("fixture db");
    conn.execute("create table messages (provider text, model text)", [])
        .expect("fixture table");
    conn.execute(
            "insert into messages values ('openrouter', 'acme/model'), ('openrouter', 'acme/model'), ('zai', 'glm-5')",
            [],
        )
        .expect("fixture rows");
    drop(conn);
    let decls = read_crush_db("crush", &db, "~/crush.db").expect("crush reads");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(decls.len(), 2);
    let openrouter = decls
        .iter()
        .find(|d| d.decl.name == "OpenRouter")
        .expect("openrouter row");
    assert_eq!(
        openrouter.decl.endpoint.as_deref(),
        Some("https://openrouter.ai/api")
    );
}

#[test]
fn cherry_current_schema_reads_configured_providers_only() {
    let dir = scratch_dir("cherry");
    let db = dir.join("cherrystudio.sqlite");
    let conn = rusqlite::Connection::open(&db).expect("fixture db");
    conn.execute(
        "create table user_provider (provider_id text, preset_provider_id text, \
             name text, endpoint_configs text, api_keys text, is_enabled integer, \
             default_chat_endpoint text, auth_config text)",
        [],
    )
    .expect("provider table");
    conn.execute(
        "create table user_model (provider_id text, model_id text)",
        [],
    )
    .expect("model table");
    conn.execute(
            "insert into user_provider values \
             ('custom1', 'openai', 'Mine', \
              '{\"openai-chat-completions\":{\"baseUrl\":\"https://llm.example.com/v1\"}}', \
              '[{\"id\":\"k1\",\"key\":\"sk-fixture-1234567890\",\"isEnabled\":1}]', 1, 'openai-chat-completions', '{\"type\":\"api-key\"}'), \
             ('presetoff', 'anthropic', 'Anthropic', '{}', '[]', 0, null, null), \
             ('local1', '', 'Local', \
              '{\"openai-chat-completions\":{\"baseUrl\":\"http://127.0.0.1:8080/v1\"}}', '[]', 1, null, null)",
            [],
        )
        .expect("provider rows");
    conn.execute("insert into user_model values ('custom1', 'm1')", [])
        .expect("model row");
    drop(conn);
    let decls = read_cherry_db("cherry", &db, "~/cherrystudio.sqlite").expect("cherry reads");
    let _ = std::fs::remove_dir_all(&dir);
    let names: Vec<&str> = decls.iter().map(|d| d.decl.name.as_str()).collect();
    assert_eq!(names, ["Mine", "Local"], "preset rows stay out");
    let text = serde_json::to_string(&decls.iter().map(|d| &d.decl).collect::<Vec<_>>())
        .expect("serialise");
    assert!(
        !text.contains("sk-fixture-1234567890"),
        "the stored key never reaches output: {text}"
    );
    assert_eq!(
        decls[0].decl.endpoint.as_deref(),
        Some("https://llm.example.com")
    );
    assert!(
        !decls[0].decl.active && !decls[1].decl.active,
        "Cherry has no single selected default"
    );
    assert_eq!(
        decls[0].decl.enabled,
        Some(true),
        "enabled with a credential"
    );
    assert_eq!(
        decls[1].decl.enabled,
        Some(false),
        "enabled with no credential reads off"
    );
}

#[test]
fn warp_custom_endpoints_read_from_settings_toml() {
    let raw = "[agents.custom_endpoints.doubleword]\nname = \"Doubleword\"\nbase_url = \"https://api.doubleword.ai/v1\"\nschema = \"openai_chat_completions\"\n\n[[agents.custom_endpoints.doubleword.models]]\nname = \"moonshotai/kimi-k3\"\n";
    let decls = read_warp(
        "warp",
        raw,
        std::path::Path::new("/x/settings.toml"),
        "~/settings.toml",
    )
    .expect("warp reads");
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.name, "Doubleword");
    assert_eq!(
        decls[0].decl.endpoint.as_deref(),
        Some("https://api.doubleword.ai")
    );
}

#[test]
fn implicit_and_managed_readers_name_their_service() {
    let path = std::path::Path::new("/x/auth.json");
    let chatgpt = read_implicit_auth(
        "chatgpt",
        &serde_json::json!({"tokens": {"access_token": "x"}}),
        "{\"tokens\": {}}",
        path,
        "~/auth.json",
    );
    assert_eq!(chatgpt[0].decl.name, "OpenAI");
    assert_eq!(chatgpt[0].decl.auth, ProviderAuth::Oauth);

    let freebuff = read_freebuff(
        "freebuff",
        &serde_json::json!({"default": {"authToken": "tok-fixture"}}),
        "{\"default\": {\"authToken\": \"tok-fixture\"}}",
        path,
        "~/credentials.json",
    );
    assert_eq!(freebuff[0].decl.name, "Freebuff");
    assert_eq!(freebuff[0].decl.auth, ProviderAuth::Oauth);
    assert_eq!(
        freebuff[0].decl.endpoint.as_deref(),
        Some("https://www.codebuff.com/api")
    );
    let text = serde_json::to_string(&freebuff[0].decl).expect("serialise");
    assert!(!text.contains("tok-fixture"), "{text}");

    let ollama = read_ollama(
        "ollama",
        &serde_json::json!({"last_model": "gemma4:e2b"}),
        "{}",
        path,
        "~/config.json",
    );
    assert_eq!(ollama[0].decl.name, "Ollama");
    assert_eq!(ollama[0].decl.auth, ProviderAuth::None);
    assert_eq!(
        ollama[0].decl.endpoint.as_deref(),
        Some("http://127.0.0.1:11434")
    );

    let hanzo = read_managed(
        "hanzo",
        &serde_json::json!({"model": "enso-auto"}),
        "{}",
        path,
        "~/settings.json",
    );
    assert_eq!(hanzo[0].decl.name, "Hanzo");

    let muse = read_muse(
        "muse",
        &serde_json::json!({"secret": "fixture-secret-value", "socket": "/tmp/x"}),
        path,
        "~/config.json",
    );
    assert_eq!(muse[0].decl.name, "Meta AI");
    assert_eq!(
        muse[0].decl.endpoint.as_deref(),
        Some("https://api.meta.ai")
    );
    let muse_text = serde_json::to_string(&muse[0].decl).expect("serialise");
    assert!(
        !muse_text.contains("fixture-secret-value"),
        "the bridge secret never reaches output: {muse_text}"
    );

    let byok = read_freebuff_byok(
        "freebuff-cli",
        &serde_json::json!([{
            "name": "Mine",
            "provider": "openai-compatible",
            "model": "m1",
            "baseUrl": "https://llm.example.com/v1",
            "credentialRef": "env:MY_KEY"
        }]),
        "[]",
        path,
        "~/connections.json",
    )
    .expect("byok reads");
    assert_eq!(byok[0].decl.name, "Mine");
    assert_eq!(byok[0].decl.auth, ProviderAuth::EnvKey);
    assert_eq!(byok[0].decl.auth_ref.as_deref(), Some("MY_KEY"));
    assert_eq!(
        byok[0].decl.endpoint.as_deref(),
        Some("https://llm.example.com")
    );
}

#[test]
fn openworker_secret_store_never_leaks_its_key() {
    let dir = scratch_dir("openworker");
    std::fs::write(dir.join("prefs.json"), r#"{"default_model": "zai:glm-5"}"#)
        .expect("prefs fixture");
    let secrets = dir.join("secrets.json");
    let doc = serde_json::json!({
        "provider:zai": {
            "api_key": "sk-fixture-openworker-key-1",
            "base_url": "https://api.z.ai/api/paas/v4",
            "key_set_at": 1
        }
    });
    let decls = read_openworker(
        "openworker",
        &doc,
        "{}",
        &secrets,
        "~/.config/coworker/secrets.json",
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(decls.len(), 1);
    let text = serde_json::to_string(&decls[0].decl).expect("serialise");
    assert!(
        !text.contains("sk-fixture-openworker-key-1"),
        "the secret-store key never reaches output: {text}"
    );
    assert_eq!(
        decls[0].decl.endpoint.as_deref(),
        Some("https://api.z.ai/api/paas")
    );
    assert!(decls[0].decl.active);
}

#[test]
fn hermes_active_model_block_is_a_provider() {
    let raw = "model:\n  default: mimo-v2.6-flash\n  provider: xiaomi\n  base_url: https://token-plan-sgp.xiaomimimo.com/v1\nproviders:\n  ollama.home.lan:\n    api: '@url:http://ollama.home.lan:11434/v1'\n";
    let doc: Value = serde_yaml_ng::from_str(raw).expect("yaml");
    let decls = read_hermes(
        "hermes",
        &doc,
        raw,
        std::path::Path::new("/x/config.yaml"),
        "~/config.yaml",
    )
    .expect("hermes reads");
    assert_eq!(decls.len(), 2, "{:?}", decls.len());
    let active = decls
        .iter()
        .find(|d| d.decl.active)
        .expect("the active model provider");
    assert_eq!(active.decl.name, "Xiaomi MiMo");
    assert_eq!(
        active.decl.endpoint.as_deref(),
        Some("https://token-plan-sgp.xiaomimimo.com")
    );
}

#[test]
fn a_default_model_names_the_active_provider() {
    let raw = "provider:\n  minimax:\n    name: MiniMax\n    options:\n      baseURL: https://agent.minimax.io/mavis/api/v1/llm/v1\ndefaultModel: minimax/MiniMax-M3.1-Flash\n";
    let doc: Value = serde_yaml_ng::from_str(raw).expect("yaml");
    let decls = read_opencode_map(
        "minimax",
        &doc,
        raw,
        std::path::Path::new("/x/config.yaml"),
        "~/config.yaml",
        &BTreeMap::new(),
        None,
    )
    .expect("minimax reads");
    assert_eq!(decls.len(), 1);
    assert!(decls[0].decl.active);
}

#[test]
fn omp_agent_database_lists_credentialled_providers() {
    let dir = scratch_dir("omp");
    let db = dir.join("agent.db");
    let conn = rusqlite::Connection::open(&db).expect("fixture db");
    conn.execute(
        "create table auth_credentials (id text, provider text, \
         credential_type text, data text, disabled_cause text)",
        [],
    )
    .expect("credentials table");
    conn.execute(
        "insert into auth_credentials values \
         ('1', 'inception', 'api_key', '{\"key\":\"sk-fixture-never-printed\"}', null), \
         ('2', 'openrouter', 'api_key', '{\"key\":\"sk-fixture-never-printed\"}', null), \
         ('3', 'ollama-cloud', 'api_key', '{\"key\":\"sk-fixture-never-printed\"}', 'signed out')",
        [],
    )
    .expect("credential rows");
    drop(conn);
    std::fs::write(
        dir.join("config.yml"),
        "modelRoles:\n  default: inception/mercury-3\n",
    )
    .expect("role file");
    let decls = read_omp_db("omp", &db, "~/.omp/agent/agent.db").expect("omp reads");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(decls.len(), 3);
    let inception = decls
        .iter()
        .find(|d| d.decl.name == "Inception")
        .expect("inception");
    assert!(inception.decl.active);
    assert_eq!(
        inception.decl.endpoint.as_deref(),
        Some("https://api.inceptionlabs.ai")
    );
    let disabled = decls
        .iter()
        .find(|d| d.decl.snippet.contains("ollama-cloud"))
        .expect("ollama cloud");
    assert!(!disabled.decl.active, "a disabled credential is not active");
    let text = serde_json::to_string(&decls.iter().map(|d| &d.decl).collect::<Vec<_>>())
        .expect("serialise");
    assert!(
        !text.contains("sk-fixture-never-printed"),
        "credential values never reach output: {text}"
    );
}

/// A VS Code-style `ItemTable` database with the given key/value rows, plus
/// its scratch directory (removed by the caller after the read).
fn vscdb(name: &str, rows: &[(&str, &str)]) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = scratch_dir(name);
    let db = dir.join("state.vscdb");
    let conn = rusqlite::Connection::open(&db).expect("fixture db");
    conn.execute("create table ItemTable (key text, value text)", [])
        .expect("ItemTable");
    for (key, value) in rows {
        conn.execute(
            "insert into ItemTable values (?1, ?2)",
            rusqlite::params![key, value],
        )
        .expect("row");
    }
    (dir, db)
}

#[test]
fn cline_reader_reads_its_schema_and_redacts_keys() {
    let (dir, db) = vscdb(
        "cline",
        &[
            (
                "workbench.claude-dev.provider",
                r#"{"apiProvider":"openrouter","openRouterBaseUrl":"https://openrouter.ai/api/v1"}"#,
            ),
            (
                "secret://{\"extensionId\":\"saoudrizwan.claude-dev\",\"key\":\"openRouterApiKey\"}",
                "sk-fixture-cline-123456",
            ),
        ],
    );
    let decls = read_cline_db("cline", &db, "~/.vscode/state.vscdb").expect("cline reads");
    let _ = std::fs::remove_dir_all(&dir);

    let openrouter = decls
        .iter()
        .find(|d| d.decl.name == "OpenRouter")
        .expect("openrouter");
    assert!(openrouter.decl.active);
    assert!(matches!(openrouter.decl.auth, ProviderAuth::ApiKey));
    assert!(
        openrouter
            .decl
            .endpoint
            .as_deref()
            .is_some_and(|endpoint| endpoint.contains("openrouter.ai")),
        "{:?}",
        openrouter.decl.endpoint
    );
    let text = serde_json::to_string(&decls.iter().map(|d| &d.decl).collect::<Vec<_>>())
        .expect("serialise");
    assert!(!text.contains("sk-fixture-cline-123456"), "{text}");
}

#[test]
fn unsloth_reader_reads_its_schema_and_redacts_keys() {
    let dir = scratch_dir("unsloth");
    let db = dir.join("unsloth.db");
    let conn = rusqlite::Connection::open(&db).expect("fixture db");
    conn.execute(
        "create table llm_providers (id text, provider_type text, \
         display_name text, base_url text)",
        [],
    )
    .expect("providers table");
    conn.execute(
        "create table credential_secrets (scope_id text, secret text)",
        [],
    )
    .expect("secrets table");
    conn.execute(
        "insert into llm_providers values ('p1', 'openai', 'Mine', 'https://llm.example.com/v1')",
        [],
    )
    .expect("provider row");
    conn.execute(
        "insert into credential_secrets values ('p1', 'sk-fixture-unsloth-123456')",
        [],
    )
    .expect("key row");
    drop(conn);

    let decls = read_unsloth_db("unsloth", &db, "~/unsloth.db").expect("unsloth reads");
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.name, "Mine");
    assert!(matches!(decls[0].decl.auth, ProviderAuth::ApiKey));
    assert!(
        decls[0]
            .decl
            .endpoint
            .as_deref()
            .is_some_and(|endpoint| endpoint.contains("llm.example.com")),
        "{:?}",
        decls[0].decl.endpoint
    );
    let text = serde_json::to_string(&decls.iter().map(|d| &d.decl).collect::<Vec<_>>())
        .expect("serialise");
    assert!(!text.contains("sk-fixture-unsloth-123456"), "{text}");
}

#[test]
fn cursor_reader_reads_its_schema_and_redacts_keys() {
    let (dir, db) = vscdb(
        "cursor",
        &[(
            "workbench.applicationUser.settings",
            r#"{"ai":{"baseUrl":"https://api.openai.com/v1","openAIBaseUrl":"https://api.openai.com/v1","apiKey":"sk-fixture-cursor-123456"}}"#,
        )],
    );
    let decls = read_cursor_db("cursor", &db, "~/.cursor/state.vscdb").expect("cursor reads");
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.name, "OpenAI");
    assert!(
        decls[0]
            .decl
            .endpoint
            .as_deref()
            .is_some_and(|endpoint| endpoint.contains("openai.com")),
        "{:?}",
        decls[0].decl.endpoint
    );
    let text = serde_json::to_string(&decls.iter().map(|d| &d.decl).collect::<Vec<_>>())
        .expect("serialise");
    assert!(!text.contains("sk-fixture-cursor-123456"), "{text}");
}

/// Cursor's account blob carries fields the row never uses (an email, and
/// whatever the vendor adds next); the declaration quotes a summary instead.
#[test]
fn cursor_snippet_summarises_the_account_blob() {
    let (dir, db) = vscdb(
        "cursor-summary",
        &[(
            "workbench.applicationUser.settings",
            r#"{"ai":{"baseUrl":"https://llm.example.com/v1","openAIBaseUrl":"https://llm.example.com/v1"},"email":"person@example.com","futureField":"value-not-in-the-row"}"#,
        )],
    );
    let decls = read_cursor_db("cursor", &db, "~/.cursor/state.vscdb").expect("cursor reads");
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(decls.len(), 1);
    let snippet = &decls[0].decl.snippet;
    assert!(snippet.contains("https://llm.example.com/v1"), "{snippet}");
    assert!(snippet.contains("credential"), "{snippet}");
    assert!(!snippet.contains("person@example.com"), "{snippet}");
    assert!(!snippet.contains("value-not-in-the-row"), "{snippet}");
}

#[test]
fn roo_reader_reads_its_schema_and_redacts_keys() {
    let (dir, db) = vscdb(
        "roo",
        &[
            (
                "workbench.roo-cline.settings",
                r#"{"apiProvider":"openrouter","openAiBaseUrl":"https://openrouter.ai/api","currentApiConfigName":"default","listApiConfigMeta":[{"apiProvider":"anthropic","name":"default"}]}"#,
            ),
            (
                "secret://{\"extensionId\":\"RooVeterinaryInc.roo-cline\",\"key\":\"rooApiKey\"}",
                "sk-fixture-roo-123456",
            ),
        ],
    );
    let decls = read_roo_db("roo", &db, "~/.vscode/state.vscdb").expect("roo reads");
    let _ = std::fs::remove_dir_all(&dir);

    let names: Vec<&str> = decls.iter().map(|d| d.decl.name.as_str()).collect();
    assert!(names.contains(&"OpenRouter"), "{names:?}");
    assert!(names.contains(&"Anthropic"), "{names:?}");
    assert!(
        decls
            .iter()
            .all(|d| matches!(d.decl.auth, ProviderAuth::ApiKey)),
        "the secret store names a key"
    );
    let text = serde_json::to_string(&decls.iter().map(|d| &d.decl).collect::<Vec<_>>())
        .expect("serialise");
    assert!(!text.contains("sk-fixture-roo-123456"), "{text}");
}

#[test]
fn trae_reader_reads_its_schema_and_redacts_keys() {
    let (dir, db) = vscdb(
        "trae",
        &[(
            "workbench.model_list_map",
            r#"{"models":[{"provider":"openai","display_name":"Trae Custom","base_url":"https://trae.example/v1","ak":"sk-fixture-trae-123456","is_default":true}]}"#,
        )],
    );
    let decls = read_trae_db("trae", &db, "~/.trae/state.vscdb").expect("trae reads");
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.name, "Trae Custom");
    assert!(decls[0].decl.active, "is_default is the active row");
    assert!(matches!(decls[0].decl.auth, ProviderAuth::ApiKey));
    let text = serde_json::to_string(&decls.iter().map(|d| &d.decl).collect::<Vec<_>>())
        .expect("serialise");
    assert!(!text.contains("sk-fixture-trae-123456"), "{text}");
}

#[test]
fn qoder_reader_reads_its_schema_and_redacts_keys() {
    let (dir, db) = vscdb(
        "qoder",
        &[(
            "workbench.customModels",
            r#"[{"provider":"openai","providerDisplayName":"Qoder OpenAI","hasApiKey":true,"apiKey":"sk-fixture-qoder-123456"}]"#,
        )],
    );
    let decls = read_qoder_db("qoder", &db, "~/.qoder/state.vscdb").expect("qoder reads");
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.name, "Qoder OpenAI");
    assert!(matches!(decls[0].decl.auth, ProviderAuth::ApiKey));
    assert!(
        decls[0]
            .decl
            .endpoint
            .as_deref()
            .is_some_and(|endpoint| endpoint.contains("openai")),
        "{:?}",
        decls[0].decl.endpoint
    );
    let text = serde_json::to_string(&decls.iter().map(|d| &d.decl).collect::<Vec<_>>())
        .expect("serialise");
    assert!(!text.contains("sk-fixture-qoder-123456"), "{text}");
}

/// A vendor database with none of the expected tables is unknown, not a panic
/// and not an empty answer. Each reader's actual outcome is pinned.
#[test]
fn a_vendor_database_with_no_known_schema_is_unknown_not_a_panic() {
    let dir = scratch_dir("empty-db");
    let db = dir.join("empty.sqlite");
    rusqlite::Connection::open(&db).expect("empty db");

    assert!(matches!(
        read_cline_db("cline", &db, "~/.vscode/state.vscdb").map(|_| ()),
        Err(ReadErr::Schema(_))
    ));
    assert!(matches!(
        read_unsloth_db("unsloth", &db, "~/unsloth.db").map(|_| ()),
        Err(ReadErr::Schema(_))
    ));
    assert!(matches!(
        read_cursor_db("cursor", &db, "~/.cursor/state.vscdb").map(|_| ()),
        Err(ReadErr::Schema(_))
    ));
    assert!(matches!(
        read_roo_db("roo", &db, "~/.vscode/state.vscdb").map(|_| ()),
        Err(ReadErr::Schema(_))
    ));
    assert!(matches!(
        read_trae_db("trae", &db, "~/.trae/state.vscdb").map(|_| ()),
        Err(ReadErr::Schema(_))
    ));
    assert!(matches!(
        read_qoder_db("qoder", &db, "~/.qoder/state.vscdb").map(|_| ()),
        Err(ReadErr::Schema(_))
    ));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn claude_model_choice_names_anthropic_active() {
    // No endpoint or credential in settings: the model choice alone still
    // says which provider Claude Code is using.
    let raw = r#"{"model":"sonnet","env":{}}"#;
    let doc = jsonc::parse_jsonc(raw).expect("json");
    let decls = read_claude_settings(
        "claude",
        &doc,
        raw,
        std::path::Path::new("/x/settings.json"),
        "~/settings.json",
    );
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.name, "Anthropic");
    assert!(decls[0].decl.active);
}

// ---------------------------------------------------------------------------
// Raycast providers.yaml
// ---------------------------------------------------------------------------

fn raycast(raw: &str) -> Vec<Raw> {
    let doc: Value = serde_yaml_ng::from_str(raw).expect("valid yaml");
    read_raycast(
        "raycast",
        &doc,
        raw,
        std::path::Path::new("/home/u/.config/raycast/ai/providers.yaml"),
        "~/.config/raycast/ai/providers.yaml",
    )
    .expect("reads")
}

#[test]
fn raycast_reads_each_custom_provider() {
    let rows = raycast(
        "providers:\n  - id: mine\n    name: My Provider\n    base_url: https://api.example.com/v1\n    models:\n      - id: m1\n        name: M1\n  - id: local\n    name: Local\n    base_url: http://127.0.0.1:1234/v1\n",
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].decl.name, "My Provider");
    assert_eq!(rows[0].decl.agent, "raycast");
    assert!(
        rows[0]
            .decl
            .endpoint
            .as_deref()
            .unwrap()
            .contains("api.example.com")
    );
    assert_eq!(
        rows[1].decl.auth,
        ProviderAuth::None,
        "a loopback provider needs no key"
    );
}

#[test]
fn raycast_names_an_inline_key_without_carrying_it() {
    let raw = "providers:\n  - id: mine\n    name: Mine\n    base_url: https://api.example.com\n    api_keys:\n      mine: sk-live-99887766\n";
    let rows = raycast(raw);
    assert_eq!(rows[0].decl.redacted, vec!["api_keys.mine".to_string()]);
    assert_eq!(rows[0].inline_secret.as_deref(), Some("api_keys.mine"));
    assert_eq!(rows[0].decl.auth, ProviderAuth::ApiKey);
    let json = serde_json::to_string(&rows[0].decl).unwrap();
    assert!(!json.contains("sk-live-99887766"), "{json}");
    assert!(!rows[0].decl.snippet.contains("sk-live-99887766"));
}

#[test]
fn raycast_keeps_a_reference_visible() {
    let rows = raycast(
        "providers:\n  - id: mine\n    name: Mine\n    api_keys:\n      mine: ${MINE_KEY}\n",
    );
    assert!(rows[0].decl.redacted.is_empty());
    assert!(rows[0].inline_secret.is_none());
    assert!(rows[0].decl.snippet.contains("${MINE_KEY}"));
}

#[test]
fn raycast_leaves_an_empty_key_to_the_agent_store() {
    let rows = raycast("providers:\n  - id: mine\n    name: Mine\n    api_keys:\n      mine: \n");
    assert_eq!(rows[0].decl.auth, ProviderAuth::ApiKey);
    assert!(rows[0].decl.redacted.is_empty());
    assert!(rows[0].inline_secret.is_none());
}

#[test]
fn raycast_reads_an_absent_list_as_nothing_and_a_wrong_shape_as_unknown() {
    assert!(raycast("{}").is_empty());
    let raw = "providers: 3";
    let doc: Value = serde_yaml_ng::from_str(raw).unwrap();
    let read = read_raycast("raycast", &doc, raw, std::path::Path::new("/x"), "~/.x");
    match read {
        Err(ReadErr::Shape(detail)) => assert!(detail.contains("providers"), "{detail}"),
        _ => panic!("a wrong-shaped providers key is unknown, not empty"),
    }
}

/// A whole scan of a scratch home: Raycast's provider file is read under
/// `raycast`, Raycast appears among the readers of a skill in Claude's shared
/// directory, and the api key never reaches the serialized snapshot.
#[test]
fn a_whole_scan_reads_raycast() {
    let root = std::env::temp_dir().join(format!(
        "atb-scan-raycast-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".config/raycast/ai")).expect("raycast dir");
    std::fs::write(
        root.join(".config/raycast/ai/providers.yaml"),
        "providers:\n  - id: mine\n    name: My Provider\n    base_url: https://api.example.com/v1\n    api_keys:\n      mine: sk-live-99887766\n",
    )
    .expect("the provider file");
    std::fs::create_dir_all(root.join(".claude/skills/from-claude")).expect("skill dir");
    std::fs::write(
        root.join(".claude/skills/from-claude/SKILL.md"),
        "---\nname: from-claude\ndescription: A shared skill.\n---\n",
    )
    .expect("the skill");

    let snap = crate::scan::scan_in(&root);
    std::fs::remove_dir_all(&root).ok();

    let provider = snap
        .providers
        .iter()
        .find(|provider| provider.agents.contains(&"raycast".to_string()))
        .expect("a provider declared by Raycast");
    assert!(
        provider
            .declarations
            .iter()
            .any(|decl| decl.agent == "raycast")
    );
    let skill = snap
        .skills
        .iter()
        .find(|skill| skill.name == "from-claude")
        .expect("the shared skill");
    assert!(
        skill.agents.contains(&"raycast".to_string()),
        "Raycast reads Claude's skill directory: {:?}",
        skill.agents
    );
    let json = serde_json::to_string(&snap).expect("the snapshot serialises");
    assert!(
        !json.contains("sk-live-99887766"),
        "the key crossed the boundary"
    );
}

/// A JSON MCP server's row quotes its own declaration even when another
/// server's `env` holds a key with the same name: `key_offset` picks the
/// shallowest match, so provenance cannot point at the other server.
#[test]
fn a_json_mcp_row_quotes_its_own_key_not_a_nested_one() {
    let root = std::env::temp_dir().join(format!(
        "atb-scan-mcp-provenance-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch home");
    std::fs::write(
        root.join(".claude.json"),
        r#"{"mcpServers":{"other":{"env":{"github":"x"}},"github":{"command":"gh"}}}"#,
    )
    .expect("the mcp config");

    let snap = crate::scan::scan_in(&root);
    std::fs::remove_dir_all(&root).ok();

    let github: Vec<&crate::model::McpServer> = snap
        .mcp
        .iter()
        .filter(|server| server.name == "github")
        .collect();
    assert!(!github.is_empty(), "the server is read");
    for server in github {
        assert!(server.snippet.contains("\"command\""), "{}", server.snippet);
        assert!(!server.snippet.contains("\"x\""), "{}", server.snippet);
    }
}

/// Two database rows in one file have no line; each key is its own finding.
#[test]
fn distinct_database_rows_each_raise_a_secret_finding() {
    let make = |name: &str| Raw {
        inline_secret: Some("api_keys".into()),
        provider_id: None,
        secret_only: false,
        secret_source: None,
        gptme_merge: false,
        decl: ProviderDeclaration {
            agent: "cherry".into(),
            name: name.into(),
            endpoint: Some(format!("https://{name}.example")),
            auth: ProviderAuth::ApiKey,
            auth_ref: None,
            active: false,
            configured: true,
            enabled: Some(true),
            from_database: true,
            source: Provenance::new("~/cherrystudio.sqlite", None),
            redacted: vec!["api_keys".into()],
            snippet: String::new(),
            normalised: None,
        },
    };
    let mut findings = Vec::new();
    let decls = dedupe(vec![make("mine"), make("other")], &mut findings);
    assert_eq!(decls.len(), 2);
    assert_eq!(
        findings
            .iter()
            .filter(|finding| finding.kind == FindingKind::SecretInPlaintext)
            .count(),
        2,
        "{findings:#?}"
    );
    // Even two rows with the same name and endpoint are two credentials.
    let mut findings = Vec::new();
    let decls = dedupe(vec![make("mine"), make("mine")], &mut findings);
    assert_eq!(decls.len(), 1);
    assert_eq!(
        findings
            .iter()
            .filter(|finding| finding.kind == FindingKind::SecretInPlaintext)
            .count(),
        2,
        "{findings:#?}"
    );
}

/// A merged gptme entry whose endpoint comes from the base file points at
/// that file's `base_url` line, not at the local file's bare `name` line.
#[test]
fn gptme_merged_entry_points_at_the_table_with_its_endpoint() {
    let local = gptme_config("[[providers]]\nname = \"acme\"\n", "config.local.toml");
    let base = gptme_config(
        "[[providers]]\nname = \"acme\"\nbase_url = \"https://acme.example/v1\"\napi_key = \"sk-fixture-token-99887766\"\n",
        "config.toml",
    );
    let decls = read_gptme_configs("gptme", &[local, base]).unwrap();
    assert_eq!(decls.len(), 1, "{decls:#?}");
    let decl = &decls[0].decl;
    assert_eq!(decl.source.file, "~/.config/gptme/config.toml");
    assert_eq!(decl.source.line, Some(3));
    assert!(decl.snippet.contains(secrets::REDACTED), "{}", decl.snippet);
    assert_eq!(decl.endpoint.as_deref(), Some("https://acme.example"));
}

/// A shadowed entry whose literal key is overridden by a more specific file
/// still flags the base file's key: both values stay on disk.
#[test]
fn gptme_shadowed_entry_flags_keys_from_every_file() {
    let local = gptme_config(
        "[[providers]]\nname = \"groq\"\nbase_url = \"https://gw.example/v1\"\napi_key = \"sk-fixture-token-11111111\"\n",
        "config.local.toml",
    );
    let base = gptme_config(
        "[[providers]]\nname = \"groq\"\napi_key = \"sk-fixture-token-99887766\"\n",
        "config.toml",
    );
    let decls = read_gptme_configs("gptme", &[local, base]).unwrap();
    let mut findings = Vec::new();
    let merged = dedupe(decls, &mut findings);
    assert!(merged.is_empty(), "a shadowed entry has no row");
    let files: Vec<&str> = findings
        .iter()
        .filter(|finding| finding.kind == FindingKind::SecretInPlaintext)
        .map(|finding| finding.evidence.file.as_str())
        .collect();
    assert_eq!(
        files,
        [
            "~/.config/gptme/config.local.toml",
            "~/.config/gptme/config.toml"
        ],
        "{findings:#?}"
    );
}

/// A custom entry whose literal key is overridden by the local file still
/// flags the base file's key without adding a second row.
#[test]
fn gptme_overridden_custom_key_is_still_flagged() {
    let local = gptme_config(
        "[[providers]]\nname = \"acme\"\nbase_url = \"https://acme.example/v1\"\napi_key = \"sk-fixture-token-11111111\"\n",
        "config.local.toml",
    );
    let base = gptme_config(
        "[[providers]]\nname = \"acme\"\napi_key = \"sk-fixture-token-99887766\"\n",
        "config.toml",
    );
    let decls = read_gptme_configs("gptme", &[local, base]).unwrap();
    let mut findings = Vec::new();
    let merged = dedupe(decls, &mut findings);
    assert_eq!(merged.len(), 1, "{merged:#?}");
    let files: Vec<&str> = findings
        .iter()
        .filter(|finding| finding.kind == FindingKind::SecretInPlaintext)
        .map(|finding| finding.evidence.file.as_str())
        .collect();
    assert_eq!(
        files,
        [
            "~/.config/gptme/config.local.toml",
            "~/.config/gptme/config.toml"
        ],
        "{findings:#?}"
    );
}

/// `read_gptme` labels declarations with its caller's agent, not a constant.
#[test]
fn gptme_reader_uses_the_caller_agent() {
    let decls = read_gptme(
        "gptme-alt",
        "[env]\nGROQ_API_KEY = \"gsk-fixture-token-99887766\"\n",
        std::path::Path::new("/x/config.toml"),
        "~/.config/gptme/config.toml",
    )
    .unwrap();
    assert_eq!(decls[0].decl.agent, "gptme-alt");
    assert!(
        decls[0].gptme_merge,
        "the gptme reader marks its own declarations for merge"
    );
}

/// The gptme-specific merge precedence does not change other agents: a
/// non-gptme merge keeps the original unknown-only auth replacement.
#[test]
fn a_non_gptme_merge_keeps_its_none_auth() {
    let make = |agent: &str, auth: ProviderAuth| Raw {
        inline_secret: None,
        provider_id: None,
        secret_only: false,
        secret_source: None,
        gptme_merge: false,
        decl: ProviderDeclaration {
            agent: agent.into(),
            name: "Gateway".into(),
            endpoint: Some("https://gw.example".into()),
            auth,
            auth_ref: None,
            active: false,
            configured: true,
            enabled: None,
            from_database: false,
            source: Provenance::new("~/config.toml", Some(1)),
            redacted: Vec::new(),
            snippet: String::new(),
            normalised: None,
        },
    };
    let mut findings = Vec::new();
    let merged = dedupe(
        vec![
            make("vibe", ProviderAuth::None),
            make("vibe", ProviderAuth::ApiKey),
        ],
        &mut findings,
    );
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].auth, ProviderAuth::None);
}

/// Legacy Gemini CLI's settings file is attributed to the `gemini` row, while
/// Antigravity's own settings file stays on `antigravity-cli`.
#[test]
fn gemini_settings_provider_is_attributed_to_the_gemini_cli_row() {
    let home = std::env::temp_dir().join(format!(
        "atb-providers-gemini-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join(".gemini/antigravity-cli")).unwrap();
    std::fs::write(
        home.join(".gemini/settings.json"),
        r#"{"security":{"auth":{"selectedType":"oauth-personal"}}}"#,
    )
    .unwrap();
    std::fs::write(
        home.join(".gemini/antigravity-cli/settings.json"),
        r#"{"model":"gemini-2.5-pro"}"#,
    )
    .unwrap();
    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let out = read_all(&tables);
        assert!(
            out.declarations.iter().any(|decl| decl.agent == "gemini"),
            "Gemini CLI's settings file is attributed to gemini: {:?}",
            out.declarations
        );
        assert_eq!(out.own_count("gemini"), Some(1));
        assert!(
            out.declarations
                .iter()
                .any(|decl| decl.agent == "antigravity-cli"),
            "Antigravity's own settings file stays attributed to antigravity-cli: {:?}",
            out.declarations
        );
    });
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn zero_provider_reads_env_stored_and_redacted_header_auth() {
    let raw = r#"{
        "activeProvider": "main",
        "providers": [
            { "name": "main", "baseURL": "https://api.example.com/v1", "apiKeyEnv": "ZERO_API_KEY" },
            { "name": "stored", "baseURL": "https://stored.example.com/v1", "apiKeyStored": true },
            { "name": "header", "baseURL": "https://header.example.com/v1", "authHeaderValue": "sk-fixture-zero-99887766" }
        ]
    }"#;
    let doc: Value = serde_json::from_str(raw).expect("valid JSON");
    let decls = read_zero(
        "zero",
        &doc,
        raw,
        std::path::Path::new("/home/u/.config/zero/config.json"),
        "~/.config/zero/config.json",
    )
    .expect("zero reads");
    assert_eq!(decls.len(), 3);

    let main = decls
        .iter()
        .find(|raw| raw.decl.active)
        .expect("the active provider");
    assert_eq!(decls.iter().filter(|raw| raw.decl.active).count(), 1);
    assert_eq!(main.decl.auth, ProviderAuth::EnvKey);
    assert_eq!(main.decl.auth_ref.as_deref(), Some("ZERO_API_KEY"));

    let stored = decls
        .iter()
        .find(|raw| {
            raw.decl
                .endpoint
                .as_deref()
                .is_some_and(|endpoint| endpoint.contains("stored.example.com"))
        })
        .expect("the stored provider");
    assert!(!stored.decl.active);
    assert_eq!(stored.decl.auth, ProviderAuth::ApiKey);
    assert_eq!(stored.decl.auth_ref, None);
    assert_eq!(stored.inline_secret, None);

    let header = decls
        .iter()
        .find(|raw| {
            raw.decl
                .endpoint
                .as_deref()
                .is_some_and(|endpoint| endpoint.contains("header.example.com"))
        })
        .expect("the header provider");
    assert_eq!(header.decl.auth, ProviderAuth::ApiKey);
    assert!(
        header
            .decl
            .redacted
            .iter()
            .any(|field| field == "authHeaderValue")
    );
    assert_eq!(header.inline_secret.as_deref(), Some("authHeaderValue"));
    let serialized = serde_json::to_string(&decls.iter().map(|raw| &raw.decl).collect::<Vec<_>>())
        .expect("the declarations serialise");
    assert!(
        !serialized.contains("sk-fixture-zero-99887766"),
        "{serialized}"
    );
}

/// Every `ProviderFormat` variant is either a binary database or has exactly
/// one text reader in `TEXT_READERS`, so a new format cannot be added without
/// registering how it is read.
#[test]
fn text_readers_cover_every_non_db_format() {
    let variants = [
        ProviderFormat::CodexToml,
        ProviderFormat::OpenCodeJson,
        ProviderFormat::VibeToml,
        ProviderFormat::GptmeToml,
        ProviderFormat::GptmeCredentialsToml,
        ProviderFormat::ZedJsonc,
        ProviderFormat::ClaudeSettings,
        ProviderFormat::ClaudeOAuth,
        ProviderFormat::GeminiSettings,
        ProviderFormat::GooseYaml,
        ProviderFormat::PiModels,
        ProviderFormat::KimiJson,
        ProviderFormat::HermesYaml,
        ProviderFormat::MinimaxYaml,
        ProviderFormat::PiYaml,
        ProviderFormat::ArrayProviders,
        ProviderFormat::FactoryJson,
        ProviderFormat::ContinueYaml,
        ProviderFormat::CherryDb,
        ProviderFormat::VsCodeJson,
        ProviderFormat::ClineDb,
        ProviderFormat::CursorDb,
        ProviderFormat::AiderYaml,
        ProviderFormat::OpenHandsJson,
        ProviderFormat::IflowJson,
        ProviderFormat::PoolsideYaml,
        ProviderFormat::KiroJson,
        ProviderFormat::AntigravityJson,
        ProviderFormat::ZcodeJson,
        ProviderFormat::JunieJson,
        ProviderFormat::DshYaml,
        ProviderFormat::RaycastYaml,
        ProviderFormat::CrushDb,
        ProviderFormat::UnslothDb,
        ProviderFormat::ImplicitAuth,
        ProviderFormat::FreebuffJson,
        ProviderFormat::OllamaJson,
        ProviderFormat::CommandCodeJson,
        ProviderFormat::ManagedJson,
        ProviderFormat::ManagedYaml,
        ProviderFormat::RooDb,
        ProviderFormat::TraeDb,
        ProviderFormat::QoderDb,
        ProviderFormat::NodDb,
        ProviderFormat::OmpDb,
        ProviderFormat::OpenWorkerJson,
        ProviderFormat::WarpToml,
        ProviderFormat::FreebuffByokJson,
        ProviderFormat::MuseJson,
        ProviderFormat::CrushJson,
        ProviderFormat::ZeroJson,
        ProviderFormat::BionicJson,
    ];
    let mut db = 0;
    for format in variants {
        if format.is_db() {
            db += 1;
            assert!(
                TEXT_READERS.iter().all(|(f, _)| *f != format),
                "{format:?} is a database format and must not have a text reader"
            );
        } else {
            assert_eq!(
                TEXT_READERS.iter().filter(|(f, _)| *f == format).count(),
                1,
                "{format:?} needs exactly one text reader"
            );
        }
    }
    assert_eq!(db, 10);
    assert_eq!(TEXT_READERS.len(), 42);
}

/// `read_source` resolves the reader from the registration table, rather than
/// from a central match; a database format has no text reader and is refused.
#[test]
fn read_source_dispatches_through_the_registration_table() {
    let raw = "model_provider = \"acme\"\n\n[model_providers.acme]\nname = \"Acme\"\nbase_url = \"https://acme.example/v1\"\n";
    let decls = read_source(
        ProviderFormat::CodexToml,
        "codex",
        raw,
        std::path::Path::new("/home/u/.codex/config.toml"),
        "~/.codex/config.toml",
        None,
    )
    .expect("codex reader");
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.agent, "codex");
    assert_eq!(
        decls[0].decl.endpoint.as_deref(),
        Some("https://acme.example")
    );
    assert!(decls[0].decl.active);

    assert!(matches!(
        read_source(
            ProviderFormat::CherryDb,
            "cherry",
            "",
            std::path::Path::new("/home/u/cherry.db"),
            "~/cherry.db",
            None,
        ),
        Err(ReadErr::Schema(_))
    ));
}

#[test]
fn bionic_external_model_reads_endpoint_and_enabled() {
    let raw = r#"{
        "models": {
            "Example: Local": { "baseUrl": "http://localhost:1234/v1", "apiKey": "", "apiStyle": "openai", "model": "qwen", "enabled": false, "comments": "Example local server" },
            "Example: OpenAI": { "baseUrl": "https://api.openai.com/v1", "apiKey": "YOUR_OPENAI_API_KEY", "apiStyle": "openai", "model": "gpt-4o", "enabled": false, "comments": "Example OpenAI server" },
            "OpenAI": { "baseUrl": "https://api.openai.com/v1", "apiKey": "YOUR_OPENAI_API_KEY", "apiStyle": "openai", "model": "gpt-4o", "enabled": true },
            "Local": { "baseUrl": "http://localhost:1234/v1", "apiKey": "lm-studio", "apiStyle": "openai", "model": "qwen2.5", "enabled": true },
            "DisabledReal": { "baseUrl": "https://disabled.example/v1", "apiKey": "sk-fixture-bionic-literal-99887766", "apiStyle": "anthropic", "model": "claude", "enabled": false }
        }
    }"#;
    let doc = jsonc::parse_jsonc(raw).expect("fixture parses");
    let decls = read_bionic(
        "bionic",
        &doc,
        raw,
        std::path::Path::new("/home/u/.lmstudio/apps/bionic/external-api-models.json"),
        "~/.lmstudio/apps/bionic/external-api-models.json",
    )
    .expect("bionic reads");
    assert_eq!(decls.len(), 3, "the two shipped examples are skipped");
    assert!(
        decls
            .iter()
            .all(|raw| !raw.decl.snippet.contains("sk-fixture")),
        "the literal key is redacted from snippets"
    );

    let openai = decls
        .iter()
        .find(|raw| raw.decl.endpoint.as_deref() == Some("https://api.openai.com"))
        .expect("the enabled OpenAI entry");
    assert!(openai.decl.active);
    assert_eq!(openai.decl.enabled, Some(true));
    assert_eq!(openai.decl.auth, ProviderAuth::Unknown);
    assert!(!openai.decl.redacted.iter().any(|field| field == "apiKey"));

    let local = decls
        .iter()
        .find(|raw| raw.decl.endpoint.as_deref() == Some("http://localhost:1234"))
        .expect("the enabled local entry");
    assert_eq!(local.decl.name, "LM Studio");
    assert!(local.decl.active);
    assert_eq!(local.decl.enabled, Some(true));
    assert_eq!(local.decl.auth, ProviderAuth::ApiKey);
    assert_eq!(
        local.inline_secret, None,
        "the dummy local key is not a secret"
    );
    assert!(!local.decl.redacted.iter().any(|field| field == "apiKey"));

    let disabled = decls
        .iter()
        .find(|raw| raw.decl.endpoint.as_deref() == Some("https://disabled.example"))
        .expect("the disabled real entry");
    assert!(!disabled.decl.active);
    assert_eq!(disabled.decl.enabled, Some(false));
    assert_eq!(disabled.decl.auth, ProviderAuth::ApiKey);
    assert!(disabled.decl.redacted.iter().any(|field| field == "apiKey"));
    assert_eq!(disabled.inline_secret.as_deref(), Some("apiKey"));

    let serialized = serde_json::to_string(&decls.iter().map(|raw| &raw.decl).collect::<Vec<_>>())
        .expect("the declarations serialise");
    assert!(
        !serialized.contains("sk-fixture-bionic-literal-99887766"),
        "{serialized}"
    );
}

#[test]
fn bionic_placeholder_key_is_not_a_secret_and_a_literal_key_is_redacted() {
    let placeholder_raw = r#"{
        "models": {
            "Lab": { "baseUrl": "https://lab.example/v1", "apiKey": "YOUR_OPENAI_API_KEY", "apiStyle": "openai", "model": "m", "enabled": true }
        }
    }"#;
    let doc = jsonc::parse_jsonc(placeholder_raw).expect("fixture parses");
    let decls = read_bionic(
        "bionic",
        &doc,
        placeholder_raw,
        std::path::Path::new("/home/u/external-api-models.json"),
        "~/.lmstudio/apps/bionic/external-api-models.json",
    )
    .expect("bionic reads");
    assert_eq!(decls.len(), 1);
    let placeholder = &decls[0];
    assert_eq!(placeholder.decl.auth, ProviderAuth::Unknown);
    assert_eq!(placeholder.inline_secret, None);
    assert!(
        placeholder.decl.redacted.is_empty(),
        "{:?}",
        placeholder.decl.redacted
    );
    let mut findings = Vec::new();
    dedupe(decls, &mut findings);
    assert!(findings.is_empty(), "{:?}", findings);

    let reference_raw = r#"{
        "models": {
            "Lab": { "baseUrl": "https://lab.example/v1", "apiKey": "${LAB_API_KEY}", "apiStyle": "openai", "model": "m", "enabled": true }
        }
    }"#;
    let doc = jsonc::parse_jsonc(reference_raw).expect("fixture parses");
    let decls = read_bionic(
        "bionic",
        &doc,
        reference_raw,
        std::path::Path::new("/home/u/external-api-models.json"),
        "~/.lmstudio/apps/bionic/external-api-models.json",
    )
    .expect("bionic reads");
    assert_eq!(decls[0].decl.auth, ProviderAuth::EnvKey);
    assert_eq!(decls[0].decl.auth_ref.as_deref(), Some("LAB_API_KEY"));
    assert_eq!(decls[0].inline_secret, None);
    let mut findings = Vec::new();
    dedupe(decls, &mut findings);
    assert!(findings.is_empty(), "{:?}", findings);

    let literal_raw = r#"{
        "models": {
            "Lab": { "baseUrl": "https://lab.example/v1", "apiKey": "sk-fixture-bionic-literal-11223344", "apiStyle": "openai", "model": "m", "enabled": true }
        }
    }"#;
    let doc = jsonc::parse_jsonc(literal_raw).expect("fixture parses");
    let decls = read_bionic(
        "bionic",
        &doc,
        literal_raw,
        std::path::Path::new("/home/u/external-api-models.json"),
        "~/.lmstudio/apps/bionic/external-api-models.json",
    )
    .expect("bionic reads");
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].decl.auth, ProviderAuth::ApiKey);
    assert_eq!(decls[0].inline_secret.as_deref(), Some("apiKey"));
    assert!(decls[0].decl.redacted.iter().any(|field| field == "apiKey"));
    let mut findings = Vec::new();
    let declarations = dedupe(decls, &mut findings);
    assert_eq!(
        findings
            .iter()
            .filter(|finding| finding.kind == FindingKind::SecretInPlaintext)
            .count(),
        1,
        "{:?}",
        findings
    );
    let serialized = serde_json::to_string(&declarations).expect("the declarations serialise")
        + &serde_json::to_string(&findings).expect("the findings serialise");
    assert!(
        !serialized.contains("sk-fixture-bionic-literal-11223344"),
        "{serialized}"
    );
}

#[test]
fn bionic_non_object_document_is_an_unrecognised_shape() {
    for raw in ["[]", "\"text\"", "3", r#"{"models":{"Broken":3}}"#] {
        let doc = jsonc::parse_jsonc(raw).expect("fixture parses");
        let result = read_bionic(
            "bionic",
            &doc,
            raw,
            std::path::Path::new("/home/u/external-api-models.json"),
            "~/.lmstudio/apps/bionic/external-api-models.json",
        );
        assert!(
            matches!(result, Err(ReadErr::Shape(_))),
            "{raw}: {result:?}"
        );
    }
}
