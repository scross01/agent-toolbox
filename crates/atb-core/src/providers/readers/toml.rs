//! Readers whose primary file is TOML.

use super::super::*;

pub(in crate::providers) fn read_codex(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    let doc: toml_edit::Document<&str> =
        toml_edit::Document::parse(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
    // What the sign-in store holds, by presence only.
    let mut store_oauth = false;
    let mut store_key = false;
    if let Some(auth) = auth_path {
        if let Ok(text) = fs::read_to_string(auth) {
            if let Ok(Value::Object(map)) = jsonc::parse_jsonc(&text) {
                store_oauth = map
                    .get("tokens")
                    .and_then(Value::as_object)
                    .is_some_and(|tokens| !tokens.is_empty());
                store_key = map
                    .get("OPENAI_API_KEY")
                    .and_then(Value::as_str)
                    .is_some_and(|key| !key.is_empty());
            }
        }
    }
    let selected = doc
        .get("model_provider")
        .and_then(|item| item.as_str())
        .map(str::to_string);

    let mut out: Vec<Raw> = Vec::new();
    let mut saw_openai = false;
    if let Some(providers) = doc
        .get("model_providers")
        .and_then(|item| item.as_table_like())
    {
        for (id, item) in providers.iter() {
            let Some(table) = item.as_table_like() else {
                return Err(ReadErr::Shape(format!(
                    "model_providers.{id} is not a table"
                )));
            };
            saw_openai = saw_openai || id == "openai";
            let name = toml_str(table, "name").unwrap_or_else(|| id.to_string());
            let declared = toml_str(table, "base_url").or_else(|| toml_str(table, "baseUrl"));
            let endpoint = endpoint_for(&name, declared.as_deref())
                .or_else(|| endpoint_for(id, declared.as_deref()));
            let env_key = toml_str(table, "env_key");
            let has_command_auth = table
                .get("auth")
                .and_then(|auth| auth.as_table_like())
                .and_then(|auth| toml_str(auth, "command"))
                .is_some()
                || table.get("auth").and_then(|auth| auth.as_str()).is_some();
            let requires = table
                .get("requires_openai_auth")
                .and_then(|item| item.as_bool())
                .unwrap_or(false);
            let (auth, auth_ref) = if let Some(env_key) = &env_key {
                (ProviderAuth::EnvKey, Some(env_key.clone()))
            } else if has_command_auth {
                (ProviderAuth::Command, None)
            } else if requires {
                if store_oauth {
                    (ProviderAuth::Oauth, None)
                } else if store_key {
                    (ProviderAuth::ApiKey, None)
                } else {
                    (ProviderAuth::Unknown, None)
                }
            } else {
                (ProviderAuth::Unknown, None)
            };
            let active = selected.as_deref() == Some(id);
            let needle = declared.as_deref().unwrap_or("");
            let (snippet, line) = snippet_at(raw, &[needle, &format!("[model_providers.{id}]")]);
            out.push(plain_decl(
                agent,
                name,
                endpoint,
                auth,
                auth_ref,
                active,
                provenance(display, path, line),
                Vec::new(),
                snippet,
            ));
        }
    }

    // `[providers.<id>]` maps (Jan, Jcode, Open Interpreter) and
    // `[model.<id>]` tables (Grok Build) spell the same declaration under
    // other table names; `[provider] default_provider` (Jcode) and
    // `[model] {provider, name, baseUrl}` (Smallcode) select within them.
    let mut toml_selected = selected.clone();
    if let Some(provider) = doc.get("provider").and_then(|item| item.as_table_like()) {
        if toml_selected.is_none() {
            toml_selected = toml_str(provider, "default_provider");
        }
    }
    if let Some(providers) = doc.get("providers").and_then(|item| item.as_table_like()) {
        for (id, item) in providers.iter() {
            let Some(table) = item.as_table_like() else {
                continue;
            };
            let name = toml_str(table, "name").unwrap_or_else(|| id.to_string());
            let declared = toml_str(table, "base_url")
                .or_else(|| toml_str(table, "baseUrl"))
                .or_else(|| toml_str(table, "url"))
                .or_else(|| toml_str(table, "api_base"));
            let endpoint = endpoint_for(&name, declared.as_deref())
                .or_else(|| endpoint_for(id, declared.as_deref()));
            let env_key = toml_str(table, "env_key")
                .or_else(|| toml_str(table, "api_key_env"))
                .or_else(|| toml_str(table, "api_key_env_var"));
            let mut redacted: Vec<String> = Vec::new();
            let mut inline_secret: Option<String> = None;
            let (auth, auth_ref) = if let Some(env_key) = env_key {
                (ProviderAuth::EnvKey, Some(env_key))
            } else if let Some(key) =
                toml_str(table, "api_key").or_else(|| toml_str(table, "apiKey"))
            {
                let (auth, auth_ref, inline) = classify_credential(&key);
                if inline {
                    redacted.push("api_key".to_string());
                    inline_secret = Some("api_key".to_string());
                }
                (auth, auth_ref)
            } else {
                (ProviderAuth::Unknown, None)
            };
            let active = toml_selected.as_deref() == Some(id);
            let (snippet, line) = snippet_at(
                raw,
                &[
                    declared.as_deref().unwrap_or(""),
                    &format!("[providers.{id}]"),
                ],
            );
            let mut decl = plain_decl(
                agent,
                name,
                endpoint,
                auth,
                auth_ref,
                active,
                provenance(display, path, line),
                redacted,
                snippet,
            );
            decl.inline_secret = inline_secret;
            out.push(decl);
        }
    }
    if let Some(model_item) = doc.get("model").and_then(|item| item.as_table_like()) {
        if model_item.get("provider").is_some()
            || model_item.get("baseUrl").is_some()
            || model_item.get("base_url").is_some()
        {
            // Smallcode's single `[model] {provider, name, baseUrl}`.
            let name = toml_str(model_item, "provider").unwrap_or_else(|| "model".to_string());
            let declared =
                toml_str(model_item, "baseUrl").or_else(|| toml_str(model_item, "base_url"));
            let endpoint = endpoint_for(&name, declared.as_deref());
            let (snippet, line) = snippet_at(raw, &[declared.as_deref().unwrap_or(""), "baseUrl"]);
            out.push(plain_decl(
                agent,
                name,
                endpoint,
                ProviderAuth::Unknown,
                None,
                true,
                provenance(display, path, line),
                Vec::new(),
                snippet,
            ));
        } else {
            // Grok Build's `[model.<id>]` tables.
            for (id, item) in model_item.iter() {
                let Some(table) = item.as_table_like() else {
                    continue;
                };
                let declared = toml_str(table, "base_url").or_else(|| toml_str(table, "baseUrl"));
                if declared.is_none() && table.get("model").is_none() {
                    continue;
                }
                let endpoint = endpoint_for(id, declared.as_deref());
                let env_key = toml_str(table, "env_key").or_else(|| toml_str(table, "api_key_env"));
                let mut redacted: Vec<String> = Vec::new();
                let mut inline_secret: Option<String> = None;
                let (auth, auth_ref) = if let Some(env_key) = env_key {
                    (ProviderAuth::EnvKey, Some(env_key))
                } else if let Some(key) = toml_str(table, "api_key") {
                    let (auth, auth_ref, inline) = classify_credential(&key);
                    if inline {
                        redacted.push("api_key".to_string());
                        inline_secret = Some("api_key".to_string());
                    }
                    (auth, auth_ref)
                } else {
                    (ProviderAuth::Unknown, None)
                };
                let (snippet, line) = snippet_at(raw, &[declared.as_deref().unwrap_or(""), id]);
                let mut decl = plain_decl(
                    agent,
                    id.to_string(),
                    endpoint,
                    auth,
                    auth_ref,
                    false,
                    provenance(display, path, line),
                    redacted,
                    snippet,
                );
                decl.inline_secret = inline_secret;
                out.push(decl);
            }
        }
    }

    // The built-in OpenAI provider needs no table: with a sign-in or a key in
    // the auth store, and no other provider selected, it is configured.
    if agent == "codex" && !saw_openai && (store_oauth || store_key) {
        let active = selected.is_none() || selected.as_deref() == Some("openai");
        let (snippet, line) = snippet_at(raw, &["model_provider", "model ="]);
        out.push(plain_decl(
            agent,
            "openai".to_string(),
            canonical_endpoint("openai").map(str::to_string),
            if store_oauth {
                ProviderAuth::Oauth
            } else {
                ProviderAuth::ApiKey
            },
            None,
            active,
            provenance(display, path, line),
            Vec::new(),
            snippet,
        ));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// OpenCode-style provider map (OpenCode, Kilo, MiMoCode, MiniMax Code)
// ---------------------------------------------------------------------------

pub(in crate::providers) fn read_vibe(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let doc: toml_edit::Document<&str> =
        toml_edit::Document::parse(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
    let mut active_provider: Option<String> = None;
    let active_model = doc
        .get("active_model")
        .and_then(|item| item.as_str())
        .map(str::to_string);
    if let Some(models) = doc.get("models").and_then(|item| item.as_array_of_tables()) {
        for table in models.iter() {
            let Some(provider) = toml_str(table, "provider") else {
                continue;
            };
            let Some(name) = toml_str(table, "name") else {
                continue;
            };
            // `active_model` holds the model's name or its alias (the label
            // the picker shows), so both identify the active provider.
            let alias = toml_str(table, "alias");
            if active_model
                .as_deref()
                .is_some_and(|active| active == name || alias.as_deref() == Some(active))
            {
                active_provider = Some(provider.clone());
            }
        }
    }

    let mut out: Vec<Raw> = Vec::new();
    let Some(providers) = doc
        .get("providers")
        .and_then(|item| item.as_array_of_tables())
    else {
        return Ok(out);
    };
    // Forge selects by `[session] provider_id`; Vibe by `active_model`.
    let session_provider = doc
        .get("session")
        .and_then(|item| item.as_table_like())
        .and_then(|session| toml_str(session, "provider_id"));
    for table in providers.iter() {
        let Some(name) = toml_str(table, "name").or_else(|| toml_str(table, "id")) else {
            continue;
        };
        let declared = toml_str(table, "api_base")
            .or_else(|| toml_str(table, "base_url"))
            .or_else(|| toml_str(table, "url"));
        let endpoint = endpoint_for(&name, declared.as_deref());
        let env_var = toml_str(table, "api_key_env_var")
            .or_else(|| toml_str(table, "api_key_env"))
            .or_else(|| toml_str(table, "api_key_var"))
            .filter(|value| !value.is_empty());
        let mut redacted: Vec<String> = Vec::new();
        let mut inline_secret: Option<String> = None;
        let (auth, auth_ref) = match &env_var {
            Some(var) => (ProviderAuth::EnvKey, Some(var.clone())),
            None => match toml_str(table, "api_key") {
                Some(key) => {
                    let (auth, auth_ref, inline) = classify_credential(&key);
                    if inline {
                        redacted.push("api_key".to_string());
                        inline_secret = Some("api_key".to_string());
                    }
                    (auth, auth_ref)
                }
                None => match &endpoint {
                    Some(endpoint) if is_loopback(endpoint) => (ProviderAuth::None, None),
                    _ => (ProviderAuth::Unknown, None),
                },
            },
        };
        let active = active_provider.as_deref() == Some(name.as_str())
            || session_provider.as_deref() == Some(name.as_str());
        let (snippet, line) = snippet_at(raw, &[declared.as_deref().unwrap_or(""), &name]);
        let mut decl = plain_decl(
            agent,
            name,
            endpoint,
            auth,
            auth_ref,
            active,
            provenance(display, path, line),
            redacted,
            snippet,
        );
        decl.inline_secret = inline_secret;
        out.push(decl);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// gptme config TOML (config.toml, config.local.toml, credentials.toml)
// ---------------------------------------------------------------------------

/// Built-in gptme API-key providers: the `[env]` variable and the provider
/// prefix it authenticates, from gptme's supported-provider table.
const GPTME_ENV_PROVIDERS: &[(&str, &str)] = &[
    ("OPENAI_API_KEY", "openai"),
    ("ANTHROPIC_API_KEY", "anthropic"),
    ("OPENROUTER_API_KEY", "openrouter"),
    ("REQUESTY_API_KEY", "requesty"),
    ("GROQ_API_KEY", "groq"),
    ("GEMINI_API_KEY", "gemini"),
    ("XAI_API_KEY", "xai"),
    ("OPENCODE_API_KEY", "opencode-go"),
    ("DEEPSEEK_API_KEY", "deepseek"),
    ("MOONSHOT_API_KEY", "moonshot"),
    ("NVIDIA_API_KEY", "nvidia"),
    ("AZURE_OPENAI_API_KEY", "azure"),
    ("GPTME_CLOUD_API_KEY", "gptme"),
];

/// gptme's built-in provider prefixes. A `[[providers]]` entry named like a
/// built-in is shadowed by the built-in and its `base_url` is ignored
/// (gptme docs), so the reader skips such an entry.
const GPTME_BUILTIN_PROVIDERS: &[&str] = &[
    "openai",
    "openai-subscription",
    "anthropic",
    "azure",
    "openrouter",
    "requesty",
    "gptme",
    "gemini",
    "groq",
    "xai",
    "grok-subscription",
    "deepseek",
    "moonshot",
    "nvidia",
    "opencode-go",
    "local",
    "mock",
];

/// Classify a credential-ish value from a gptme config. gptme does not
/// expand a `${VAR}` or `{env:VAR}` template, in `[env]` or in an inline
/// `api_key`, so such a value is a placeholder literal, not an environment
/// reference. The `classify_credential` rules still catch a real plaintext
/// key.
fn classify_gptme_credential(value: &str) -> (ProviderAuth, Option<String>, bool) {
    let trimmed = value.trim();
    if trimmed.starts_with('$') || (trimmed.starts_with("{env:") && trimmed.ends_with('}')) {
        // Not an env reference gptme expands, and not a usable key either.
        return (ProviderAuth::Unknown, None, false);
    }
    classify_credential(trimmed)
}

pub(in crate::providers) fn read_gptme(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let config = GptmeConfig {
        raw: raw.to_string(),
        path: path.to_path_buf(),
        display: display.to_string(),
        agent: agent.to_string(),
        label: agent.to_string(),
    };
    read_gptme_configs(agent, &[config]).map_err(|(_, err)| err)
}

struct GptmeDoc<'a> {
    config: &'a GptmeConfig,
    doc: toml_edit::Document<&'a str>,
}

/// One custom `[[providers]]` entry after gptme's merge-by-name: a field from
/// the local file wins over the same field in the base file, and the first
/// table that declared the name keeps the row's provenance.
struct GptmeCustom<'a> {
    name: String,
    file: &'a GptmeDoc<'a>,
    table: &'a toml_edit::Table,
    base_url: Option<String>,
    /// Where the winning `base_url` sits; the row's provenance follows it.
    base_url_source: Option<(&'a GptmeDoc<'a>, Option<u32>)>,
    api_key: Option<String>,
    /// Where the inline key that survived the merge actually sits.
    api_key_source: Option<(&'a GptmeDoc<'a>, Option<u32>)>,
    /// Every inline `api_key` literal written for this name, in any file.
    api_key_literals: Vec<(&'a GptmeDoc<'a>, Option<u32>)>,
    api_key_env: Option<String>,
}

/// Read gptme config files as gptme merges them: `configs` is in override
/// order (`config.local.toml`, `config.toml`, then the read-only
/// `config.runtime.toml` defaults), so the first file that sets a key wins.
/// Every fact keeps the file it came from as its provenance. A parse error
/// returns the index of the bad file.
pub(in crate::providers) fn read_gptme_configs(
    agent: &str,
    configs: &[GptmeConfig],
) -> Result<Vec<Raw>, (usize, ReadErr)> {
    let mut docs: Vec<GptmeDoc> = Vec::with_capacity(configs.len());
    for (index, config) in configs.iter().enumerate() {
        let doc: toml_edit::Document<&str> = toml_edit::Document::parse(config.raw.as_str())
            .map_err(|e| (index, ReadErr::Parse(e.to_string())))?;
        docs.push(GptmeDoc { config, doc });
    }

    // `[env]` as gptme sees it: the first file that sets a usable key wins.
    // An empty or non-string override is not a value, so it does not hide the
    // base file's key (gptme cannot use it either way).
    let env_entry = |key: &str| -> Option<(&toml_edit::Item, &GptmeDoc, String)> {
        for file in &docs {
            let Some(item) = file
                .doc
                .get("env")
                .and_then(|item| item.as_table_like())
                .and_then(|table| table.get(key))
            else {
                continue;
            };
            let Some(value) = item.as_str().filter(|value| !value.is_empty()) else {
                continue;
            };
            return Some((item, file, value.to_string()));
        }
        None
    };
    let env_value = |key: &str| -> Option<String> { env_entry(key).map(|(_, _, value)| value) };

    // gptme selects a provider from `[models].default` (preferred) or
    // `[env].MODEL`; both hold `<provider>/<model>` or just `<provider>`.
    // `resolve_model_source` ranks `[models].default` above `[env].MODEL`
    // across the merged config, not per file, so look for the default in
    // every file first; within one key the local override wins. `[env]` reads
    // only the bare name, so `GPTME_MODEL` there is not a selection (it is a
    // shell alias gptme reads from the process environment).
    let mut selection: Option<(&toml_edit::Item, &GptmeDoc, String)> = None;
    for key in ["default", "MODEL"] {
        for file in &docs {
            let item = if key == "default" {
                file.doc
                    .get("models")
                    .and_then(|item| item.as_table_like())
                    .and_then(|models| models.get(key))
            } else {
                file.doc
                    .get("env")
                    .and_then(|item| item.as_table_like())
                    .and_then(|table| table.get(key))
            };
            let Some(item) = item else {
                continue;
            };
            let Some(value) = item.as_str().filter(|value| !value.is_empty()) else {
                continue;
            };
            selection = Some((item, file, value.to_string()));
            break;
        }
        if selection.is_some() {
            break;
        }
    }
    let selection_line = selection.as_ref().and_then(|(item, file, _)| {
        toml_item_line(file.config.raw.as_str(), Some(*item)).map(|line| (line, *file))
    });
    let selected_model = selection.as_ref().map(|(_, _, value)| value.clone());
    let selected_provider = selected_model
        .as_deref()
        .and_then(|model| model.split('/').next())
        .map(str::trim)
        .filter(|provider| !provider.is_empty())
        .map(str::to_string);
    // Provider ids are matched without case: gptme ids are conventionally
    // lowercase, but a file may spell them differently.
    let selects = |provider: &str| {
        selected_provider
            .as_deref()
            .is_some_and(|selected| selected.eq_ignore_ascii_case(provider))
    };

    let mut out: Vec<Raw> = Vec::new();
    let mut selection_handled = false;
    // `OPENAI_API_KEY` backs `local/` and custom providers that name it. Do
    // not also show an inactive OpenAI row for it.
    let mut openai_consumed = selects("local") && env_value("OPENAI_API_KEY").is_some();

    // Custom `[[providers]]` entries, merged by name the way gptme merges
    // them: a field set in config.local.toml wins over the same field in
    // config.toml or config.runtime.toml, and a field only a base file sets
    // still applies. A `providers` value that is not an array of tables is a
    // shape error (gptme warns and reads none), so they are unknown here,
    // not zero.
    let mut custom: Vec<GptmeCustom> = Vec::new();
    for (index, file) in docs.iter().enumerate() {
        let Some(item) = file.doc.get("providers") else {
            continue;
        };
        let Some(providers) = item.as_array_of_tables() else {
            return Err((
                index,
                ReadErr::Shape("[[providers]] should be an array of tables".to_string()),
            ));
        };
        let raw = file.config.raw.as_str();
        for table in providers.iter() {
            let Some(name) = toml_str(table, "name") else {
                continue;
            };
            let name = name.trim().to_string();
            let base_url = toml_str(table, "base_url");
            let api_key = toml_str(table, "api_key");
            let api_key_env = toml_str(table, "api_key_env");
            let api_key_source = table
                .get("api_key")
                .map(|item| (file, toml_item_line(raw, Some(item))));
            let base_url_source = base_url.as_ref().and_then(|_| {
                table
                    .get("base_url")
                    .map(|item| (file, toml_item_line(raw, Some(item))))
            });
            let api_key_inline = api_key
                .as_deref()
                .is_some_and(|key| classify_gptme_credential(key).2);
            if let Some(entry) = custom
                .iter_mut()
                .find(|entry| entry.name.eq_ignore_ascii_case(&name))
            {
                // Local fields win; this file only fills what is missing.
                if entry.base_url.is_none() && base_url.is_some() {
                    entry.base_url = base_url;
                    entry.base_url_source = base_url_source;
                }
                if entry.api_key.is_none() && api_key.is_some() {
                    entry.api_key = api_key;
                    entry.api_key_source = api_key_source;
                }
                // A literal key overridden by a more specific file is still
                // on disk, so it still needs its own finding.
                if api_key_inline {
                    if let Some(source) = api_key_source {
                        entry.api_key_literals.push(source);
                    }
                }
                if entry.api_key_env.is_none() {
                    entry.api_key_env = api_key_env;
                }
            } else {
                custom.push(GptmeCustom {
                    name,
                    file,
                    table,
                    base_url,
                    base_url_source,
                    api_key,
                    api_key_source,
                    api_key_literals: if api_key_inline {
                        api_key_source.into_iter().collect()
                    } else {
                        Vec::new()
                    },
                    api_key_env,
                });
            }
        }
    }

    for entry in &custom {
        let GptmeCustom {
            name,
            file,
            table,
            base_url,
            base_url_source,
            api_key,
            api_key_source,
            api_key_literals,
            api_key_env,
        } = entry;
        let raw = file.config.raw.as_str();
        // A built-in shadows a custom entry with its name: gptme ignores its
        // base_url. A key written in it is still on disk, so raise the
        // plaintext-credential finding without emitting a provider row.
        if GPTME_BUILTIN_PROVIDERS
            .iter()
            .any(|builtin| builtin.eq_ignore_ascii_case(name))
        {
            // Every key written in a shadowed entry, in every file, is still
            // on disk; each one raises its own finding and no provider row.
            let mut secrets_found: Vec<(String, Option<Provenance>)> = api_key_literals
                .iter()
                .map(|(key_file, line)| {
                    (
                        "api_key".to_string(),
                        Some(provenance(
                            &key_file.config.display,
                            &key_file.config.path,
                            *line,
                        )),
                    )
                })
                .collect();
            if let Some(var) = api_key_env.as_deref().filter(|var| !var.is_empty()) {
                // A built-in env key is checked by the built-in loop.
                let builtin_key = GPTME_ENV_PROVIDERS
                    .iter()
                    .any(|(key, _)| key.eq_ignore_ascii_case(var));
                if !builtin_key {
                    if let Some((item, env_file, value)) = env_entry(var) {
                        let (_, _, inline) = classify_gptme_credential(&value);
                        if inline {
                            let source = toml_item_line(env_file.config.raw.as_str(), Some(item))
                                .map(|line| {
                                    provenance(
                                        &env_file.config.display,
                                        &env_file.config.path,
                                        Some(line),
                                    )
                                });
                            secrets_found.push((format!("env.{var}"), source));
                        }
                    }
                }
            }
            let (snippet, line) = match toml_item_line(raw, table.get("name")) {
                Some(line) => snippet_at_line(raw, Some(line)),
                None => snippet_at(raw, &[name]),
            };
            for (field, secret_source) in secrets_found {
                let mut decl = plain_decl(
                    agent,
                    name.clone(),
                    None,
                    ProviderAuth::Unknown,
                    None,
                    false,
                    provenance(&file.config.display, &file.config.path, line),
                    vec![field.clone()],
                    snippet.clone(),
                )
                .with_id(name);
                decl.inline_secret = Some(field);
                decl.secret_source = secret_source;
                decl.secret_only = true;
                out.push(decl);
            }
            continue;
        }
        if api_key_env.as_deref() == Some("OPENAI_API_KEY") {
            openai_consumed = true;
        }
        let endpoint = endpoint_for(name, base_url.as_deref());
        let mut redacted: Vec<String> = Vec::new();
        let mut inline_secret: Option<String> = None;
        let mut secret_source: Option<Provenance> = None;
        let (auth, auth_ref) = if let Some(var) =
            api_key_env.as_deref().filter(|var| !var.is_empty())
        {
            // `[env]` in the merged config may hold the variable gptme
            // falls back to; a literal value there is still a plaintext key.
            match env_entry(var) {
                Some((item, env_file, value)) => {
                    let (auth, auth_ref, inline) = classify_gptme_credential(&value);
                    if inline {
                        let field = format!("env.{var}");
                        redacted.push(field.clone());
                        inline_secret = Some(field);
                        secret_source = toml_item_line(env_file.config.raw.as_str(), Some(item))
                            .map(|line| {
                                provenance(
                                    &env_file.config.display,
                                    &env_file.config.path,
                                    Some(line),
                                )
                            });
                    }
                    (auth, auth_ref)
                }
                None => (ProviderAuth::EnvKey, Some(var.to_string())),
            }
        } else if let Some(key) = api_key {
            let (auth, auth_ref, inline) = classify_gptme_credential(key);
            if inline {
                redacted.push("api_key".to_string());
                inline_secret = Some("api_key".to_string());
                secret_source = api_key_source
                    .map(|(file, line)| provenance(&file.config.display, &file.config.path, line));
            }
            (auth, auth_ref)
        } else {
            // gptme falls back to `<NAME>_API_KEY` from the environment when
            // the entry names neither a key nor a variable. Report a value
            // written in `[env]`, but do not claim the variable: the stored
            // key in credentials.toml is a second source, so an unset one
            // stays unknown.
            let implicit = format!("{}_API_KEY", name.to_uppercase().replace('-', "_"));
            match env_entry(&implicit) {
                Some((item, env_file, value)) => {
                    let (auth, auth_ref, inline) = classify_gptme_credential(&value);
                    if inline {
                        let field = format!("env.{implicit}");
                        redacted.push(field.clone());
                        inline_secret = Some(field);
                        secret_source = toml_item_line(env_file.config.raw.as_str(), Some(item))
                            .map(|line| {
                                provenance(
                                    &env_file.config.display,
                                    &env_file.config.path,
                                    Some(line),
                                )
                            });
                    }
                    (auth, auth_ref)
                }
                None => match &endpoint {
                    Some(endpoint) if is_loopback(endpoint) => (ProviderAuth::None, None),
                    _ => (ProviderAuth::Unknown, None),
                },
            }
        };
        // An inline `api_key` beside `api_key_env` is still a plaintext
        // secret, even when the env var supplies the key gptme uses.
        if api_key_env.as_deref().is_some_and(|var| !var.is_empty()) {
            if let Some(key) = api_key {
                let (_, _, inline) = classify_gptme_credential(key);
                if inline {
                    redacted.push("api_key".to_string());
                    if inline_secret.is_none() {
                        inline_secret = Some("api_key".to_string());
                        secret_source = api_key_source.map(|(file, line)| {
                            provenance(&file.config.display, &file.config.path, line)
                        });
                    }
                }
            }
        }
        let active = selects(name);
        if active {
            selection_handled = true;
        }
        // The row's provenance is the table that supplies its endpoint (the
        // first file with a `base_url`), or the first table that declared
        // the name when no file declares one.
        let (prov_file, prov_raw, prov_line): (&GptmeDoc, &str, Option<u32>) =
            match *base_url_source {
                Some((target, line)) => (target, target.config.raw.as_str(), line),
                None => (*file, raw, toml_item_line(raw, table.get("name"))),
            };
        let (snippet, line) = match prov_line {
            Some(line) => snippet_at_line(prov_raw, Some(line)),
            None => snippet_at(prov_raw, &[base_url.as_deref().unwrap_or(""), name]),
        };
        let effective_secret = secret_source
            .as_ref()
            .map(|source| (source.file.clone(), source.line));
        let effective_is_api_key = inline_secret.as_deref() == Some("api_key");
        let mut decl = plain_decl(
            agent,
            name.clone(),
            endpoint.clone(),
            auth,
            auth_ref,
            active,
            provenance(&prov_file.config.display, &prov_file.config.path, line),
            redacted,
            snippet,
        )
        .with_id(name);
        decl.inline_secret = inline_secret;
        decl.secret_source = secret_source;
        out.push(decl);
        // A literal `api_key` overridden by, or written beside, the effective
        // credential is still plaintext on disk; flag it without a second row.
        for (key_file, key_line) in api_key_literals {
            let source = provenance(&key_file.config.display, &key_file.config.path, *key_line);
            let same_as_effective = effective_is_api_key
                && effective_secret
                    .as_ref()
                    .is_some_and(|(file, line)| *file == source.file && *line == source.line);
            if same_as_effective {
                continue;
            }
            let (extra_snippet, extra_line) = match key_line {
                Some(_) => snippet_at_line(key_file.config.raw.as_str(), *key_line),
                None => snippet_at(key_file.config.raw.as_str(), &[name]),
            };
            let mut extra = plain_decl(
                agent,
                name.clone(),
                endpoint.clone(),
                ProviderAuth::Unknown,
                None,
                false,
                provenance(&key_file.config.display, &key_file.config.path, extra_line),
                vec!["api_key".to_string()],
                extra_snippet,
            )
            .with_id(name);
            extra.inline_secret = Some("api_key".to_string());
            extra.secret_source = Some(source);
            extra.secret_only = true;
            out.push(extra);
        }
    }

    // Built-in providers: a non-empty API key in `[env]`.
    let azure_endpoint = env_value("AZURE_OPENAI_ENDPOINT");
    let gptme_cloud_endpoint = env_value("GPTME_CLOUD_BASE_URL");
    for (env_key, provider) in GPTME_ENV_PROVIDERS {
        if *provider == "openai" && openai_consumed && !selects("openai") {
            continue;
        }
        let Some((item, env_file, value)) = env_entry(env_key) else {
            continue;
        };
        let raw = env_file.config.raw.as_str();
        // Two providers have no fixed default: Azure OpenAI is per-resource,
        // and the gptme cloud URL is set at login.
        let declared = match *provider {
            "azure" => azure_endpoint.as_deref(),
            "gptme" => gptme_cloud_endpoint.as_deref(),
            _ => None,
        };
        let (auth, auth_ref, inline) = classify_gptme_credential(&value);
        let mut redacted: Vec<String> = Vec::new();
        let mut inline_secret = None;
        if inline {
            let field = format!("env.{env_key}");
            redacted.push(field.clone());
            inline_secret = Some(field);
        }
        let active = selects(provider);
        if active {
            selection_handled = true;
        }
        let (snippet, line) = match toml_item_line(raw, Some(item)) {
            Some(line) => snippet_at_line(raw, Some(line)),
            None => snippet_at(raw, &[env_key]),
        };
        let mut decl = plain_decl(
            agent,
            (*provider).to_string(),
            endpoint_for(provider, declared),
            auth,
            auth_ref,
            active,
            provenance(&env_file.config.display, &env_file.config.path, line),
            redacted,
            snippet,
        )
        .with_id(provider);
        decl.inline_secret = inline_secret;
        out.push(decl);
    }

    // `local/` models use OPENAI_BASE_URL (or the older OPENAI_API_BASE) as
    // their endpoint.
    if selects("local") && !selection_handled {
        let declared = env_value("OPENAI_BASE_URL").or_else(|| env_value("OPENAI_API_BASE"));
        let credential = env_value("OPENAI_API_KEY");
        if declared.is_some() || credential.is_some() {
            let endpoint = endpoint_for("local", declared.as_deref());
            let mut redacted: Vec<String> = Vec::new();
            let mut inline_secret: Option<String> = None;
            let mut secret_source: Option<Provenance> = None;
            let (auth, auth_ref) = match env_entry("OPENAI_API_KEY") {
                Some((item, key_file, value)) => {
                    let (auth, auth_ref, inline) = classify_gptme_credential(&value);
                    if inline {
                        redacted.push("env.OPENAI_API_KEY".to_string());
                        inline_secret = Some("env.OPENAI_API_KEY".to_string());
                        secret_source = toml_item_line(key_file.config.raw.as_str(), Some(item))
                            .map(|line| {
                                provenance(
                                    &key_file.config.display,
                                    &key_file.config.path,
                                    Some(line),
                                )
                            });
                    }
                    (auth, auth_ref)
                }
                None if endpoint.as_deref().is_some_and(is_loopback) => (ProviderAuth::None, None),
                None => (ProviderAuth::Unknown, None),
            };
            let (snippet, line, sel_display, sel_path) = match selection_line {
                Some((line, target)) => {
                    let (snippet, line) = snippet_at_line(target.config.raw.as_str(), Some(line));
                    (
                        snippet,
                        line,
                        target.config.display.clone(),
                        target.config.path.as_path(),
                    )
                }
                None => {
                    let first = &docs[0].config;
                    let (snippet, line) = snippet_at(
                        first.raw.as_str(),
                        &[declared.as_deref().unwrap_or("MODEL")],
                    );
                    (snippet, line, first.display.clone(), first.path.as_path())
                }
            };
            let mut decl = plain_decl(
                agent,
                "local".to_string(),
                endpoint,
                auth,
                auth_ref,
                true,
                provenance(&sel_display, sel_path, line),
                redacted,
                snippet,
            )
            .with_id("local");
            decl.inline_secret = inline_secret;
            decl.secret_source = secret_source;
            out.push(decl);
            selection_handled = true;
        }
    }

    // A selected provider with no declaration of its own (a subscription
    // sign-in, or a key supplied from the environment) still names the
    // provider gptme is configured to use.
    if !selection_handled {
        if let Some(provider) = selected_provider.as_deref() {
            let (snippet, line, sel_display, sel_path) = match selection_line {
                Some((line, target)) => {
                    let (snippet, line) = snippet_at_line(target.config.raw.as_str(), Some(line));
                    (
                        snippet,
                        line,
                        target.config.display.clone(),
                        target.config.path.as_path(),
                    )
                }
                None => {
                    let first = &docs[0].config;
                    let (snippet, line) = snippet_at(
                        first.raw.as_str(),
                        &[selected_model.as_deref().unwrap_or("")],
                    );
                    (snippet, line, first.display.clone(), first.path.as_path())
                }
            };
            let endpoint = canonical_endpoint(provider)
                .map(str::to_string)
                .or_else(|| {
                    if provider.eq_ignore_ascii_case("azure") {
                        azure_endpoint.clone()
                    } else if provider.eq_ignore_ascii_case("gptme") {
                        gptme_cloud_endpoint.clone()
                    } else {
                        None
                    }
                });
            out.push(
                plain_decl(
                    agent,
                    provider.to_string(),
                    endpoint,
                    ProviderAuth::Unknown,
                    None,
                    true,
                    provenance(&sel_display, sel_path, line),
                    Vec::new(),
                    snippet,
                )
                .with_id(provider),
            );
        }
    }

    for raw in &mut out {
        raw.gptme_merge = true;
    }
    Ok(out)
}

pub(in crate::providers) fn read_gptme_credentials(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let doc: toml_edit::Document<&str> =
        toml_edit::Document::parse(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
    let mut out: Vec<Raw> = Vec::new();
    let Some(providers) = doc.get("providers").and_then(|item| item.as_table_like()) else {
        return Ok(out);
    };
    for (id, item) in providers.iter() {
        let Some(value) = item.as_str() else {
            continue;
        };
        if value.is_empty() {
            continue;
        }
        let line = toml_item_line(raw, providers.get(id));
        let snippet = format!("{id} = {}", secrets::REDACTED);
        out.push(
            plain_decl(
                agent,
                id.to_string(),
                canonical_endpoint(id).map(str::to_string),
                ProviderAuth::ApiKey,
                None,
                false,
                provenance(display, path, line),
                Vec::new(),
                snippet,
            )
            .with_id(id),
        );
    }
    for raw in &mut out {
        raw.gptme_merge = true;
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Zed settings JSONC
// ---------------------------------------------------------------------------
