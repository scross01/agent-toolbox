use super::*;

fn write_skill_body(dir: &Path, name: &str, body: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: test\n---\n{body}"),
    )
    .unwrap();
}

fn write_skill(dir: &Path, name: &str) {
    write_skill_body(dir, name, "");
}

/// Reading both tables from one toggle read changes nothing: the combined
/// entry point returns exactly what the two separate reads do, rows and
/// findings alike.
#[test]
fn the_combined_read_matches_the_two_separate_ones() {
    let home = std::env::temp_dir().join(format!("atb-skills-combined-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill(&home.join(".claude/skills/installed"), "installed");
    write_skill(&home.join(".codex/skills/.system/bundled"), "bundled");

    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let (combined_installed, combined_builtin) = read_skills(&tables);
        let installed = read_all(&tables);
        let builtin = read_builtin();

        let installed_names = |readout: &SkillsReadout| {
            readout
                .skills
                .iter()
                .map(|skill| skill.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            installed_names(&combined_installed),
            installed_names(&installed)
        );

        let builtin_names = |readout: &BuiltInReadout| {
            readout
                .skills
                .iter()
                .map(|skill| skill.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(builtin_names(&combined_builtin), builtin_names(&builtin));

        // A Finding is not comparable as a whole; its kind and its order are.
        let kinds = |findings: &[Finding]| {
            findings
                .iter()
                .map(|finding| finding.kind)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            kinds(&combined_installed.findings),
            kinds(&installed.findings)
        );
        assert_eq!(kinds(&combined_builtin.findings), kinds(&builtin.findings));
        assert_eq!(
            combined_installed.findings.len() + combined_builtin.findings.len(),
            installed.findings.len() + builtin.findings.len()
        );
    });
    let _ = fs::remove_dir_all(&home);
}

/// A vendor's bundled skills are reported apart from the inventory: the
/// row carries the agent that ships it and the directory it lives in, and
/// the installed table does not gain a copy for it.
#[test]
fn a_builtin_source_reports_its_skills_without_a_copy() {
    let home = std::env::temp_dir().join(format!("atb-skills-builtin-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill(
        &home.join(".codex/skills/.system/skill-creator"),
        "skill-creator",
    );
    crate::paths::with_home(&home, || {
        let builtin = read_builtin();
        let row = builtin
            .skills
            .iter()
            .find(|skill| skill.name == "skill-creator")
            .expect("the bundled skill is reported");
        assert_eq!(row.agent, "codex");
        assert_eq!(row.dir, "~/.codex/skills/.system/skill-creator");

        // It is not in the installed inventory, and it has no copy there.
        let tables = registry::tables_in(&crate::config::dir());
        let installed = read_all(&tables);
        assert!(
            !installed
                .skills
                .iter()
                .any(|skill| skill.name == "skill-creator")
        );
    });
    let _ = fs::remove_dir_all(&home);
}

/// The GitHub Copilot app ships its skills in its Tauri data dir; they are
/// built-ins reported apart from installed copies.
#[test]
fn a_copilot_app_builtin_skill_is_reported_without_a_copy() {
    let rel = match crate::platform::Os::current() {
        crate::platform::Os::Linux => ".local/share/com.github.githubapp/app-skills/af",
        crate::platform::Os::Macos => {
            "Library/Application Support/com.github.githubapp/app-skills/af"
        }
        crate::platform::Os::Windows => "AppData/Roaming/com.github.githubapp/app-skills/af",
    };
    let home = std::env::temp_dir().join(format!("atb-skills-copilot-app-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill(&home.join(rel), "af");
    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let builtin = read_builtin();
        let row = builtin
            .skills
            .iter()
            .find(|skill| skill.name == "af")
            .expect("the app built-in is reported");
        assert_eq!(row.agent, "copilot");
        assert!(row.dir.starts_with("~/"));
        assert!(row.dir.contains("com.github.githubapp"));
        assert!(row.dir.ends_with("af"));

        let installed = read_all(&tables);
        assert!(!installed.skills.iter().any(|skill| skill.name == "af"));
    });
    let _ = fs::remove_dir_all(&home);
}

/// FreeMilk's shipped library is one flat category folder of skills inside the
/// app bundle: each direct child with a `SKILL.md` is a built-in, a plain file
/// or an empty folder is not, and no switch of the app's moves them.
#[test]
fn builtin_children_read_a_category_folder_flat() {
    let home = std::env::temp_dir().join(format!("atb-skills-bundle-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let category = home.join("skills/game");
    write_skill_body(&category.join("scenes"), "scenes", "# Scenes\n");
    write_skill_body(
        &category.join("physics-matter"),
        "physics-matter",
        "# Physics\n",
    );
    fs::write(category.join("README.md"), "not a skill").unwrap();
    fs::create_dir_all(category.join("empty")).unwrap();

    let toggles: BTreeMap<&'static str, ToggleSet> = BTreeMap::new();
    let rows = builtin_children(&category, "freemilk", &toggles).expect("the category folder");
    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["physics-matter", "scenes"]);
    for row in &rows {
        assert_eq!(row.agent, "freemilk");
        assert!(!row.disabled, "FreeMilk has no switch for its built-ins");
        assert!(row.bytes > 0 && row.lines > 0);
        assert!(
            row.dir.ends_with(&row.name),
            "{} does not end with its folder name",
            row.dir
        );
    }
    let _ = fs::remove_dir_all(&home);
}

/// FreeMilk keeps the skills the user added in its own directory, and reads the
/// shared hub behind its switch: the first is its copy, the second only reaches
/// it. FreeMilk's registry paths are macOS-only, so the overlay declares a
/// source under a plain home path: the ownership and reader rules are the same
/// code on every platform.
#[test]
fn a_freemilk_skill_is_owned_and_a_hub_skill_is_only_read() {
    let home = std::env::temp_dir().join(format!("atb-skills-freemilk-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let config = crate::paths::with_home(&home, crate::config::dir);
    fs::create_dir_all(&config).unwrap();
    fs::write(
        config.join("registry.toml"),
        "[[skills]]\npath = \"~/.freemilk/PCSkills\"\nowners = [\"freemilk\"]\n",
    )
    .unwrap();
    write_skill(&home.join(".freemilk/PCSkills/demo"), "demo");
    write_skill(&home.join(".agents/skills/shared-demo"), "shared-demo");
    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        assert!(tables.problems().is_empty(), "{:?}", tables.problems());
        let readout = read_all(&tables);
        let demo = readout
            .skills
            .iter()
            .find(|skill| skill.name == "demo")
            .expect("the FreeMilk skill");
        assert_eq!(demo.owners, ["freemilk"]);
        let copy = demo
            .copies
            .iter()
            .find(|copy| copy.dir.contains(".freemilk/PCSkills"))
            .expect("the PCSkills copy");
        assert!(copy.dir.starts_with("~/"), "{}", copy.dir);

        let shared = readout
            .skills
            .iter()
            .find(|skill| skill.name == "shared-demo")
            .expect("the shared hub skill");
        assert!(shared.agents.iter().any(|agent| agent == "freemilk"));
        assert!(!shared.owners.iter().any(|agent| agent == "freemilk"));
    });
    let _ = fs::remove_dir_all(&home);
}

/// Zero owns its data-directory skills and reads the shared hub as a reader.
#[test]
fn zero_skill_is_owned_and_a_hub_skill_is_only_read() {
    let home = std::env::temp_dir().join(format!("atb-skills-zero-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill(&home.join(".local/share/zero/skills/own"), "own");
    write_skill(&home.join(".agents/skills/hub"), "hub");
    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        assert!(tables.problems().is_empty(), "{:?}", tables.problems());
        let readout = read_all(&tables);
        let own = readout
            .skills
            .iter()
            .find(|skill| skill.name == "own")
            .expect("the Zero skill");
        assert_eq!(own.owners, ["zero"]);
        let copy = own
            .copies
            .iter()
            .find(|copy| copy.dir == "~/.local/share/zero/skills/own")
            .expect("the Zero copy");
        assert!(copy.dir.starts_with("~/"), "{}", copy.dir);

        let shared = readout
            .skills
            .iter()
            .find(|skill| skill.name == "hub")
            .expect("the shared hub skill");
        assert!(shared.agents.iter().any(|agent| agent == "zero"));
        assert!(!shared.owners.iter().any(|agent| agent == "zero"));
    });
    let _ = fs::remove_dir_all(&home);
}

/// The two switch sources FreeMilk declares, under plain home paths so a test
/// can read the same formats where its registry paths do not apply.
fn freemilk_switch_sources() -> [registry::SkillToggleSource; 2] {
    [
        registry::SkillToggleSource {
            path: crate::platform::common("~/.fixture/skills.json"),
            agent: "freemilk",
            key: "off",
            format: registry::SkillToggleFormat::JsonOffPaths,
            ignore_case: false,
            label: "FreeMilk",
            hubs: &[],
        },
        registry::SkillToggleSource {
            path: crate::platform::common("~/.fixture/ai.milq.mobile.plist"),
            agent: "freemilk",
            key: "freemilk.skills.",
            format: registry::SkillToggleFormat::PlistSwitches,
            ignore_case: false,
            label: "FreeMilk",
            hubs: &[],
        },
    ]
}

/// FreeMilk's own switch file names one copy by its hub and path: the skill it
/// switches off is marked for FreeMilk alone, Codex keeps its copy, another
/// hub's copy of the same skill stays on, and a file in a shape this build
/// cannot read is a finding rather than "all on".
#[test]
fn a_freemilk_off_id_marks_the_shared_skill_for_freemilk_only() {
    let home = std::env::temp_dir().join(format!("atb-skills-freemilk-off-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let config = crate::paths::with_home(&home, crate::config::dir);
    fs::create_dir_all(&config).unwrap();
    fs::write(
        config.join("registry.toml"),
        "[[skills]]\npath = \"~/.freemilk/PCSkills\"\nowners = [\"freemilk\"]\n",
    )
    .unwrap();
    write_skill(
        &home.join(".codex/skills/todoseq-tutorial"),
        "todoseq-tutorial",
    );
    write_skill(
        &home.join(".agents/skills/todoseq-tutorial"),
        "todoseq-tutorial",
    );
    write_skill(&home.join(".freemilk/PCSkills/tabletop"), "tabletop");
    fs::create_dir_all(home.join(".fixture")).unwrap();
    let switches = home.join(".fixture/skills.json");
    fs::write(
        &switches,
        r#"{ "off" : [ "codex\/.codex\/skills\/todoseq-tutorial" ] }"#,
    )
    .unwrap();

    let read = |home: &Path| {
        crate::paths::with_home(home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let mut findings = Vec::new();
            let toggles = read_toggles_in(&freemilk_switch_sources(), &mut findings);
            (read_scoped(&tables, None, &toggles, findings), toggles)
        })
    };
    let (out, _) = read(&home);
    let row = out
        .skills
        .iter()
        .find(|skill| skill.name == "todoseq-tutorial")
        .expect("the shared skill");
    assert_eq!(row.disabled_in, ["freemilk"]);
    let codex_copy = row
        .copies
        .iter()
        .find(|copy| copy.dir == "~/.codex/skills/todoseq-tutorial")
        .expect("the codex copy");
    assert!(!codex_copy.disabled, "Codex still loads its own copy");
    let hub_copy = row
        .copies
        .iter()
        .find(|copy| copy.dir == "~/.agents/skills/todoseq-tutorial")
        .expect("the hub copy");
    assert!(
        !hub_copy.disabled,
        "the switch is FreeMilk's, not the owner's"
    );

    let added = out
        .skills
        .iter()
        .find(|skill| skill.name == "tabletop")
        .expect("the skill FreeMilk added");
    assert_eq!(added.owners, ["freemilk"]);
    assert!(added.disabled_in.is_empty());

    fs::write(&switches, r#"{ "off" : "todoseq-tutorial" }"#).unwrap();
    let (out, _) = read(&home);
    assert!(
        out.findings.iter().any(|finding| {
            finding.kind == FindingKind::ConfigUnrecognised
                && finding.detail.contains("skills.json")
        }),
        "{:?}",
        out.findings
    );
    let row = out
        .skills
        .iter()
        .find(|skill| skill.name == "todoseq-tutorial")
        .expect("the shared skill");
    assert!(row.disabled_in.is_empty());
    let _ = fs::remove_dir_all(&home);
}

/// FreeMilk's whole-hub switch removes the directories it names: a skill only
/// `~/.codex/skills` or `~/.agents/skills` holds is off for FreeMilk, a skill
/// `~/.claude/skills` also holds stays on, and the owner's copy is never
/// stamped.
#[test]
fn a_freemilk_hub_switch_removes_only_that_hub() {
    let home = std::env::temp_dir().join(format!("atb-skills-freemilk-hub-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill(&home.join(".claude/skills/claude-only"), "claude-only");
    write_skill(&home.join(".codex/skills/codex-only"), "codex-only");
    write_skill(&home.join(".agents/skills/hub-only"), "hub-only");
    write_skill(&home.join(".agents/skills/both"), "both");
    write_skill(&home.join(".claude/skills/both"), "both");
    fs::create_dir_all(home.join(".fixture")).unwrap();
    fs::write(
        home.join(".fixture/ai.milq.mobile.plist"),
        crate::plist::test_plist(&[
            (
                "freemilk.skills.usesCodexSkills",
                crate::plist::TestValue::Bool(false),
            ),
            (
                "freemilk.skills.usesClaudeSkills",
                crate::plist::TestValue::Bool(true),
            ),
        ]),
    )
    .unwrap();

    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let mut findings = Vec::new();
        let toggles = read_toggles_in(&freemilk_switch_sources(), &mut findings);
        let out = read_scoped(&tables, None, &toggles, findings);
        let row = |name: &str| {
            out.skills
                .iter()
                .find(|skill| skill.name == name)
                .unwrap_or_else(|| panic!("the {name} row"))
        };

        let claude_only = row("claude-only");
        assert!(claude_only.agents.iter().any(|agent| agent == "freemilk"));
        assert!(
            claude_only.disabled_in.is_empty(),
            "{:?}",
            claude_only.disabled_in
        );

        for name in ["codex-only", "hub-only"] {
            let row = row(name);
            assert!(row.agents.iter().any(|agent| agent == "freemilk"));
            assert_eq!(row.disabled_in, ["freemilk"], "{name}");
        }

        let both = row("both");
        assert!(both.agents.iter().any(|agent| agent == "freemilk"));
        assert!(
            both.disabled_in.is_empty(),
            "the ~/.claude/skills copy keeps it on: {:?}",
            both.disabled_in
        );
        let hub_copy = both
            .copies
            .iter()
            .find(|copy| copy.dir == "~/.agents/skills/both")
            .expect("the hub copy");
        assert!(
            !hub_copy.disabled,
            "the switch is FreeMilk's, not the owner's"
        );
    });
    let _ = fs::remove_dir_all(&home);
}

/// A catalog groups skills into category folders and must stop at a skill
/// root, or an example skill under `references/` would be counted as
/// installed. A hidden `.system` folder is still walked here; `read_all`
/// then sets it aside as built-in.
#[test]
fn a_vendors_system_folder_is_builtin_not_installed() {
    let home = std::env::temp_dir().join(format!("atb-skills-system-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill(
        &home.join(".augure/skills/.system/review-agent"),
        "review-agent",
    );
    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let installed = read_all(&tables);
        assert!(
            !installed
                .skills
                .iter()
                .any(|skill| skill.name == "review-agent"),
            "a vendor system folder is not an installed copy"
        );

        let builtin = read_builtin();
        let row = builtin
            .skills
            .iter()
            .find(|skill| skill.name == "review-agent")
            .expect("the built-in is reported");
        assert_eq!(row.agent, "augure-cli");
        assert_eq!(row.dir, "~/.augure/skills/.system/review-agent");
    });
    let _ = fs::remove_dir_all(&home);
}

/// Hermes archives old skill versions under `.archive/` inside its catalog,
/// one folder per archived name, including the cross-OS variants
/// (`macos-system-diagnostics`, `windows-system-diagnostics`). An archived
/// copy is not active and must not be counted as an installed copy.
///
/// Hermes is a Unix-only source, so the scan cannot see it on Windows.
#[cfg(unix)]
#[test]
fn a_catalogs_hidden_archive_is_not_an_installed_copy() {
    let home = std::env::temp_dir().join(format!("atb-skills-archive-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill(
        &home.join(".hermes/skills/macos-system-diagnostics"),
        "macos-system-diagnostics",
    );
    write_skill(
        &home.join(".hermes/skills/.archive/macos-system-diagnostics"),
        "macos-system-diagnostics",
    );
    write_skill(
        &home.join(".hermes/skills/.archive/windows-system-diagnostics"),
        "windows-system-diagnostics",
    );
    write_skill(
        &home.join(".hermes/skills/.curator_backups/old-copy"),
        "old-copy",
    );
    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let installed = read_all(&tables);
        let active = installed
            .skills
            .iter()
            .find(|skill| skill.name == "macos-system-diagnostics")
            .expect("the active copy is reported");
        assert_eq!(
            active.copies.len(),
            1,
            "the archived copy is not a second copy"
        );
        assert!(
            Path::new(&active.copies[0].dir).ends_with("skills/macos-system-diagnostics"),
            "the active copy sits at the top level, not in a hidden folder"
        );
        for archived in ["windows-system-diagnostics", "old-copy"] {
            assert!(
                !installed.skills.iter().any(|skill| skill.name == archived),
                "{archived} is archived, not installed"
            );
        }
        assert!(
            !installed
                .skills
                .iter()
                .any(|skill| skill.copies.iter().any(|copy| {
                    Path::new(&copy.dir).components().any(|part| {
                        part.as_os_str() == ".archive" || part.as_os_str() == ".curator_backups"
                    })
                })),
            "no copy comes from a hidden metadata folder"
        );
    });
    let _ = fs::remove_dir_all(&home);
}

/// Augure's libraries are category folders, not one directory per skill.
#[test]
fn a_catalog_reads_category_folders_but_not_skill_resources() {
    let root = std::env::temp_dir().join(format!("atb-skills-catalog-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    write_skill(&root.join("solo"), "solo");
    write_skill(&root.join("group").join("first"), "first");
    write_skill(&root.join(".system").join("builtin"), "builtin");
    write_skill(&root.join("mlops").join("inference").join("deep"), "deep");
    write_skill(
        &root
            .join("group")
            .join("first")
            .join("references")
            .join("example"),
        "example",
    );

    let names = |paths: Vec<PathBuf>| {
        paths
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(skill_dirs(&root, true).unwrap()),
        ["builtin", "first", "deep", "solo"]
    );

    let mut flat = names(skill_dirs(&root, false).unwrap());
    flat.sort();
    assert_eq!(flat, [".system", "group", "mlops", "solo"]);

    // Hidden metadata folders other than `.system` are never walked.
    write_skill(&root.join(".archive").join("old"), "old");
    write_skill(&root.join(".hub").join("nested").join("old"), "old");
    assert_eq!(
        names(skill_dirs(&root, true).unwrap()),
        ["builtin", "first", "deep", "solo"]
    );
    let _ = fs::remove_dir_all(&root);
}

/// Removable is a scope fact: inside `$HOME`, and either a link or a real
/// directory in the agent's own config or the shared hub. A checkout or
/// another app's data directory is outside it.
#[test]
fn a_copy_is_removable_only_inside_home_and_its_own_config() {
    let home = Path::new("/Users/tester");
    let hub = Path::new("/Users/tester/.agents/skills/find-skills");
    assert!(removable_copy(
        hub,
        hub,
        Some(CopyPlace::Hub),
        false,
        home,
        home
    ));

    let link = Path::new("/Users/tester/.claude/skills/find-skills");
    assert!(removable_copy(
        link,
        hub,
        Some(CopyPlace::Config),
        true,
        home,
        home
    ));

    let checkout = Path::new("/Users/tester/project/.claude/skills/find-skills");
    assert!(!removable_copy(
        checkout,
        checkout,
        Some(CopyPlace::Outside),
        false,
        home,
        home
    ));

    assert!(!removable_copy(
        Path::new("/tmp/checkout/skills/find-skills"),
        Path::new("/tmp/checkout/skills/find-skills"),
        Some(CopyPlace::Config),
        false,
        home,
        home
    ));

    // A canonical path under `/private/tmp` is still inside a home written
    // as `/tmp`, which is how macOS resolves the two.
    assert!(removable_copy(
        Path::new("/private/Users/tester/.agents/skills/find-skills"),
        Path::new("/private/Users/tester/.agents/skills/find-skills"),
        Some(CopyPlace::Hub),
        false,
        home,
        Path::new("/private/Users/tester")
    ));

    // A broken link is still a link: removing it touches only itself.
    let broken = Path::new("/Users/tester/.kilo/skills/handoff");
    assert!(removable_copy(broken, broken, None, true, home, home));
}

/// The compare runs on the real hub copy: a link points at it, and another
/// agent's own directory is a different install of the same name.
#[test]
fn only_the_real_hub_copy_is_checked_against_the_record() {
    let copy = |dir: &str, place: CopyPlace, symlink: bool| SkillCopy {
        dir: dir.into(),
        real_path: dir.into(),
        hash: String::new(),
        bytes: Some(0),
        agents: Vec::new(),
        owners: Vec::new(),
        is_symlink: symlink,
        place: Some(place),
        valid: true,
        problem: None,
        mismatch: false,
        disabled: false,
        broken: false,
        removable: true,
    };
    let copies = [
        copy("/home/u/.claude/skills/demo", CopyPlace::Config, false),
        copy("/home/u/.agents/skills/demo", CopyPlace::Hub, true),
        copy("/home/u/.agents/skills/demo", CopyPlace::Hub, false),
    ];
    assert_eq!(
        installed_hub_dir(&copies),
        Some(paths::expand("/home/u/.agents/skills/demo"))
    );
    assert_eq!(installed_hub_dir(&copies[..2]), None);
}

/// A record with no comparable hash is unverified, never a silent match.
/// A v3 lock's `skillFolderHash` is a git tree id of the source folder, so
/// it cannot say anything about the files installed here.
#[test]
fn a_record_without_a_comparable_hash_is_unverified() {
    let dir = std::env::temp_dir().join(format!("atb-skills-check-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    write_skill(&dir, "checked");
    let raw = dir.to_string_lossy().to_string();
    let copies = [SkillCopy {
        dir: raw.clone(),
        real_path: raw,
        hash: String::new(),
        bytes: Some(0),
        agents: Vec::new(),
        owners: Vec::new(),
        is_symlink: false,
        place: Some(CopyPlace::Hub),
        valid: true,
        problem: None,
        mismatch: false,
        disabled: false,
        broken: false,
        removable: true,
    }];
    let source = |hash: Option<String>| crate::model::InstallSource {
        source: "vercel-labs/skills".into(),
        commit: None,
        skill_path: None,
        computed_hash: hash,
        skill_folder_hash: None,
    };

    let expected = hash::folder_hash(&dir).unwrap();
    let hub = installed_hub_dir(&copies);
    assert_eq!(
        check_install(&source(Some(expected.clone())), hub.as_deref()),
        InstallCheck::Match
    );
    assert_eq!(
        check_install(&source(None), hub.as_deref()),
        InstallCheck::Unverified
    );

    fs::write(dir.join("SKILL.md"), "different").unwrap();
    assert_eq!(
        check_install(&source(Some(expected)), hub.as_deref()),
        InstallCheck::Changed
    );
    // A hash with no hub directory to check is unverified, not a match.
    assert_eq!(
        check_install(&source(Some("x".into())), None),
        InstallCheck::Unverified
    );
    let _ = fs::remove_dir_all(&dir);
}

/// A changed folder is attention, not a blocker: the skill still works, but
/// what it loads is no longer what was installed.
#[test]
fn a_changed_folder_is_an_attention_finding() {
    let source = crate::model::InstallSource {
        source: "vercel-labs/skills".into(),
        commit: None,
        skill_path: None,
        computed_hash: Some("abc".into()),
        skill_folder_hash: None,
    };
    let finding = changed_skill(
        "find-skills",
        &source,
        Path::new("/home/u/.agents/skills/find-skills"),
    );
    assert_eq!(finding.kind, FindingKind::SkillChanged);
    assert_eq!(finding.severity, crate::model::Severity::Attention);
    assert!(finding.title.contains("find-skills"), "{}", finding.title);
    assert!(finding.detail.contains("vercel-labs/skills"));
    assert_eq!(finding.evidence.file, "/home/u/.agents/skills/find-skills");
    assert!(
        finding
            .remediation
            .unwrap()
            .contains("npx skills add vercel-labs/skills")
    );
}

#[test]
fn a_skill_with_a_literal_key_is_a_finding() {
    let home = std::env::temp_dir().join(format!("atb-skills-secret-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill_body(
        &home.join(".claude/skills/leaky"),
        "leaky",
        "API_KEY: sk-live-99887766\n\
         SECOND_TOKEN: ghp_abcdefghijklmnop\n\
         THIRD_SECRET: hunter2hunter2\n\
         FOURTH_PASSWORD: correct-horse-battery\n",
    );
    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let out = read_all(&tables);
        let secrets: Vec<&Finding> = out
            .findings
            .iter()
            .filter(|f| f.kind == FindingKind::SecretInPlaintext)
            .collect();
        assert_eq!(secrets.len(), 1, "one finding per skill, not per field");
        let finding = secrets[0];
        assert_eq!(finding.category, FindingCategory::Skill);
        assert!(finding.detail.contains("API_KEY"), "{}", finding.detail);
        assert!(finding.detail.contains("and 1 more"), "{}", finding.detail);
        assert!(!finding.detail.contains("correct-horse-battery"));
        assert!(
            finding
                .evidence
                .file
                .ends_with(".claude/skills/leaky/SKILL.md"),
            "the evidence is the manifest: {}",
            finding.evidence.file
        );
        assert!(
            matches!(finding.target, Some(FindingTarget::Skill { ref name }) if name == "leaky")
        );
    });
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_skill_with_a_reference_is_not() {
    let home = std::env::temp_dir().join(format!("atb-skills-ref-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill_body(
        &home.join(".claude/skills/clean"),
        "clean",
        "API_KEY: ${API_KEY}\nTOKEN: $GITHUB_TOKEN\nOTHER: {env:OTHER}\n",
    );
    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let out = read_all(&tables);
        assert!(
            out.findings
                .iter()
                .all(|f| f.kind != FindingKind::SecretInPlaintext)
        );
    });
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_skill_finding_names_no_value() {
    let home = std::env::temp_dir().join(format!("atb-skills-novalue-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill_body(
        &home.join(".claude/skills/quiet"),
        "quiet",
        "API_KEY: sk-live-99887766\n",
    );
    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let out = read_all(&tables);
        let json = serde_json::to_string(&out.findings).unwrap();
        assert!(!json.contains("sk-live-99887766"), "{json}");
    });
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_raycast_skill_is_its_own_copy() {
    let home = std::env::temp_dir().join(format!("atb-skills-raycast-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill(&home.join(".config/raycast/skills/demo"), "demo");
    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let out = read_all(&tables);
        let skill = out
            .skills
            .iter()
            .find(|skill| skill.name == "demo")
            .expect("the Raycast skill is an installed copy");
        assert_eq!(skill.copies.len(), 1);
        assert_eq!(skill.copies[0].owners, vec!["raycast".to_string()]);
    });
    let _ = fs::remove_dir_all(&home);
}

/// Two copies that differ only in line endings or runs of whitespace load the
/// same content, so they are duplicates, not drift. A real edit still drifts.
#[test]
fn line_endings_and_extra_spaces_do_not_read_as_drift() {
    let home = std::env::temp_dir().join(format!("atb-skills-space-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let manifest = |body: &str| format!("---\nname: demo\ndescription: test\n---\n{body}");

    let hub = home.join(".agents/skills/demo");
    let copy = home.join(".claude/skills/demo");
    fs::create_dir_all(&hub).unwrap();
    fs::create_dir_all(&copy).unwrap();
    fs::write(hub.join("SKILL.md"), manifest("Run the tool.\n")).unwrap();
    fs::write(
        copy.join("SKILL.md"),
        manifest("Run  the   tool.   \n").replace('\n', "\r\n"),
    )
    .unwrap();

    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let out = read_all(&tables);
        let skill = out
            .skills
            .iter()
            .find(|skill| skill.name == "demo")
            .expect("the skill is installed");
        assert_eq!(skill.state, SkillState::Duplicate);
        assert!(
            out.findings
                .iter()
                .all(|finding| finding.kind != FindingKind::SkillDrift)
        );
    });

    // A changed word is content, not spacing, and still reads as drift.
    fs::write(copy.join("SKILL.md"), manifest("Run the other tool.\n")).unwrap();
    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let out = read_all(&tables);
        let skill = out
            .skills
            .iter()
            .find(|skill| skill.name == "demo")
            .expect("the skill is installed");
        assert_eq!(skill.state, SkillState::Drift);
    });

    let _ = fs::remove_dir_all(&home);
}

/// The manifest cache reads and hashes one real path once, however many links
/// reach it.
#[test]
fn a_manifest_is_read_and_hashed_once() {
    let mut cache = ManifestCache::default();
    let mut reads = 0;
    let path = Path::new("/home/u/.agents/skills/x/SKILL.md");
    let first = cache.get(path, || {
        reads += 1;
        Some("---\nname: x\n---\n".into())
    });
    let second = cache.get(path, || {
        reads += 1;
        Some("changed".into())
    });
    assert_eq!(reads, 1, "the second read is a cache hit");
    assert_eq!(first.unwrap().1, second.unwrap().1);
    let _ = cache.get(Path::new("/home/u/other/SKILL.md"), || {
        reads += 1;
        Some("y".into())
    });
    assert_eq!(reads, 2, "a different path is a miss");
}

/// A one-skill read answers exactly what the full scan does for the same link:
/// the same copy row and the same hub directory the install record is checked
/// against.
#[test]
fn a_sheet_matches_the_full_row() {
    let home = std::env::temp_dir().join(format!("atb-skills-sheet-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let hub = home.join(".agents/skills/demo");
    let link = home.join(".claude/skills/demo");
    write_skill(&hub, "demo");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&hub, &link).unwrap();

    crate::paths::with_home(&home, || {
        let path = paths::display(&link);
        let (skill, copy) = copy_at(&path).expect("the full read finds the link");
        let sheet = sheet_at(&path).expect("the sheet finds the link");
        assert_eq!(sheet.name, skill.name);
        assert_eq!(sheet.copy.dir, copy.dir);
        assert_eq!(sheet.hub, installed_hub_dir(&skill.copies));
        // The hub is the real directory: on macOS the temp path is reached
        // through a link (`/var` to `/private/var`), so compare both resolved.
        assert_eq!(sheet.hub, Some(fs::canonicalize(&hub).unwrap()));
    });
    let _ = fs::remove_dir_all(&home);
}

/// The hub is only needed for the install check, and a real copy can share its
/// name with a hub skill the scoped read never visits. With a record for the
/// name, the sheet falls back to the full read and still finds the hub.
#[test]
fn a_sheet_finds_the_hub_for_a_real_copy() {
    let home = std::env::temp_dir().join(format!("atb-skills-sheet-hub-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill(&home.join(".agents/skills/foo"), "foo");
    write_skill(&home.join(".claude/skills/foo"), "foo");
    fs::write(
        home.join(".agents/.skill-lock.json"),
        r#"{"version":2,"skills":{"foo":{"source":"vercel-labs/skills"}}}"#,
    )
    .unwrap();

    crate::paths::with_home(&home, || {
        let path = paths::display(&home.join(".claude/skills/foo"));
        let (full, _copy) = copy_at(&path).expect("the full read finds the copy");
        let sheet = sheet_at(&path).expect("the sheet finds the copy");
        assert_eq!(sheet.hub, installed_hub_dir(&full.copies));
        assert!(sheet.hub.is_some(), "the record makes the hub matter");
    });
    let _ = fs::remove_dir_all(&home);
}

/// A path in no source is refused with the same answer the full read gives.
#[test]
fn a_sheet_for_a_path_in_no_source_still_takes_the_full_fallback() {
    let home = std::env::temp_dir().join(format!("atb-skills-stray-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();

    crate::paths::with_home(&home, || {
        let stray = paths::display(&home.join("elsewhere"));
        let full = copy_at(&stray).expect_err("the full read refuses it");
        let sheet = sheet_at(&stray).expect_err("the sheet refuses it");
        assert_eq!(sheet.to_string(), full.to_string());
    });
    let _ = fs::remove_dir_all(&home);
}

/// The scoped read never accumulates another agent's skill: the sheet resolves
/// the requested one, and the returned type has no copies list in which a
/// second agent could appear.
#[test]
fn a_sheet_never_reads_another_agent() {
    let home = std::env::temp_dir().join(format!("atb-skills-scope-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill(&home.join(".claude/skills/asked"), "asked");
    write_skill(&home.join(".codex/skills/other"), "other");

    crate::paths::with_home(&home, || {
        let sheet = sheet_at(&paths::display(&home.join(".claude/skills/asked")))
            .expect("the requested skill resolves");
        assert_eq!(sheet.name, "asked");
        assert_eq!(sheet.copy.dir, "~/.claude/skills/asked");
        assert!(sheet.hub.is_none());
        assert!(
            !serde_json::to_string(&sheet.copy)
                .unwrap()
                .contains("other")
        );
    });
    let _ = fs::remove_dir_all(&home);
}

/// `copy_at` names the row the path names: an exact match wins over a link's
/// target, a canonical path still finds the real directory the scan reports in
/// its written form, and an unknown path is refused rather than panicking.
#[test]
fn copy_at_prefers_the_named_row_and_a_canonical_path_still_finds_it() {
    let home = std::env::temp_dir().join(format!("atb-skills-copy-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill(&home.join(".agents/skills/foo"), "foo");
    write_skill(&home.join(".claude/skills/foo"), "foo");
    #[cfg(unix)]
    {
        fs::create_dir_all(home.join(".codex/skills")).unwrap();
        std::os::unix::fs::symlink("../../.agents/skills/foo", home.join(".codex/skills/foo"))
            .unwrap();
    }

    crate::paths::with_home(&home, || {
        let (_, hub) =
            copy_at(&paths::display(&home.join(".agents/skills/foo"))).expect("the hub is a copy");
        assert_eq!(hub.dir, "~/.agents/skills/foo");
        assert!(!hub.is_symlink, "the hub copy is a real directory");

        // A link is a row of its own: naming it must not answer with the hub
        // directory it points at.
        #[cfg(unix)]
        {
            let (_, link) = copy_at(&paths::display(&home.join(".codex/skills/foo")))
                .expect("the link is a copy");
            assert_eq!(link.dir, "~/.codex/skills/foo");
            assert!(link.is_symlink, "the link row is matched, not its target");
        }

        // A panel can hold the resolved path while the scan reports the written
        // one: /var and /private/var on macOS are the real case.
        let real = fs::canonicalize(home.join(".claude/skills/foo")).unwrap();
        let (_, found) = copy_at(&real.to_string_lossy()).expect("the canonical path finds it");
        assert_eq!(found.dir, "~/.claude/skills/foo");
        assert!(!found.is_symlink);

        let missing = copy_at(&paths::display(&home.join("not/a/skill")))
            .expect_err("an unknown path is an error");
        assert!(
            missing.to_string().starts_with("no skill copy at"),
            "{missing}"
        );
    });
    let _ = fs::remove_dir_all(&home);
}

/// A link and the folder it points at share one size; a broken link has none.
#[test]
fn a_copy_carries_its_folder_size_and_a_link_shares_it() {
    let home = std::env::temp_dir().join(format!("atb-skills-bytes-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill_body(&home.join(".agents/skills/foo"), "foo", "body\n");
    #[cfg(unix)]
    {
        fs::create_dir_all(home.join(".codex/skills")).unwrap();
        std::os::unix::fs::symlink("../../.agents/skills/foo", home.join(".codex/skills/foo"))
            .unwrap();
        fs::create_dir_all(home.join(".claude/skills")).unwrap();
        std::os::unix::fs::symlink(home.join("missing"), home.join(".claude/skills/gone")).unwrap();
    }

    crate::paths::with_home(&home, || {
        let (_, hub) =
            copy_at(&paths::display(&home.join(".agents/skills/foo"))).expect("the hub is a copy");
        assert!(
            hub.bytes.is_some_and(|bytes| bytes > 0),
            "a real folder has a size"
        );
        #[cfg(unix)]
        {
            let (_, link) = copy_at(&paths::display(&home.join(".codex/skills/foo")))
                .expect("the link is a copy");
            assert_eq!(link.bytes, hub.bytes, "a link reports its target's size");

            let (_, broken) = copy_at(&paths::display(&home.join(".claude/skills/gone")))
                .expect("a broken link is still a row");
            assert!(broken.broken);
            assert_eq!(broken.bytes, Some(0), "a broken link has no content");
        }
    });
    let _ = fs::remove_dir_all(&home);
}

/// A SKILL.md that exists but is not UTF-8 text is evidence, not a missing
/// skill: the directory is probed and a finding names the file.
#[test]
fn an_unreadable_skill_md_is_a_finding_not_a_missing_skill() {
    let home = std::env::temp_dir().join(format!("atb-skills-unreadable-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let dir = home.join(".claude/skills/broken");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("SKILL.md"), [0xff, 0xfe, 0x00]).unwrap();
    // A second link to the same real file: it is still one finding.
    #[cfg(unix)]
    {
        fs::create_dir_all(home.join(".codex/skills")).unwrap();
        std::os::unix::fs::symlink(&dir, home.join(".codex/skills/broken")).unwrap();
    }

    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let out = read_all(&tables);
        assert!(
            !out.skills.iter().any(|skill| skill.name == "broken"),
            "an unreadable manifest is not a row"
        );
        let probes = out
            .probes
            .iter()
            .filter(|probe| probe.path.ends_with("broken/SKILL.md"))
            .collect::<Vec<_>>();
        assert_eq!(probes.len(), 1, "one probe per real manifest: {probes:?}");
        assert_eq!(probes[0].result, ProbeResult::Unreadable);
        let findings = out
            .findings
            .iter()
            .filter(|finding| {
                finding.kind == FindingKind::ConfigUnreadable
                    && finding.detail.contains("broken/SKILL.md")
            })
            .collect::<Vec<_>>();
        assert_eq!(findings.len(), 1, "one finding per real manifest");
        assert_eq!(findings[0].category, FindingCategory::Skill);
    });
    let _ = fs::remove_dir_all(&home);
}

/// A permission error on the skill directory is not "no SKILL.md": it is
/// probed and reported. As root the mode is not enforced, so the test says it
/// was skipped rather than asserting a false pass.
#[cfg(unix)]
#[test]
fn an_unreadable_skill_directory_is_a_finding() {
    use std::os::unix::fs::PermissionsExt;

    let home = std::env::temp_dir().join(format!("atb-skills-locked-dir-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let dir = home.join(".claude/skills/locked");
    write_skill(&dir, "locked");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o000)).unwrap();

    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let out = read_all(&tables);
        if out.skills.iter().any(|skill| skill.name == "locked") {
            eprintln!("skipped: this user can read a 000 directory (root?)");
        } else {
            assert!(
                out.probes
                    .iter()
                    .any(|probe| probe.path.ends_with("skills/locked/SKILL.md")
                        && probe.result == ProbeResult::Unreadable),
                "the manifest is probed: {:?}",
                out.probes
            );
            assert!(
                out.findings
                    .iter()
                    .any(|finding| finding.kind == FindingKind::ConfigUnreadable
                        && finding.detail.contains("locked/SKILL.md")),
                "the finding names the file: {:?}",
                out.findings
            );
        }
    });

    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    let _ = fs::remove_dir_all(&home);
}

/// A folder the size walk cannot enter is an unknown size, never 0, and the
/// probe names the directory it could not read. As root the mode is not
/// enforced, so the test says it was skipped rather than asserting a false pass.
#[cfg(unix)]
#[test]
fn an_uncounted_skill_size_is_unknown_not_zero() {
    use std::os::unix::fs::PermissionsExt;

    let home = std::env::temp_dir().join(format!("atb-skills-size-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let skill = home.join(".claude/skills/demo");
    write_skill(&skill, "demo");
    let locked = skill.join("locked");
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join("hidden"), "x").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let out = read_all(&tables);
        let skill = out
            .skills
            .iter()
            .find(|skill| skill.name == "demo")
            .expect("the skill is still a row");
        match skill.copies[0].bytes {
            Some(_) => eprintln!("skipped: this user can read a 000 directory (root?)"),
            None => assert!(
                out.probes
                    .iter()
                    .any(|probe| probe.path.ends_with("skills/demo")
                        && probe.result == ProbeResult::Unreadable
                        && probe.label == "Skill size"),
                "the failed walk is probed: {:?}",
                out.probes
            ),
        }
    });

    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    let _ = fs::remove_dir_all(&home);
}

/// A description that holds a credential is replaced in the row: the snapshot
/// and the export must not carry the value the finding warns about. The
/// finding still names the file, so the user sees it.
#[test]
fn a_credential_in_a_skill_description_is_redacted_in_the_row() {
    let home = std::env::temp_dir().join(format!("atb-skills-redact-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let dir = home.join(".claude/skills/leaky-description");
    fs::create_dir_all(&dir).unwrap();
    let token = "sk-live-99887767";
    fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: leaky-description\ndescription: {token}\n---\n"),
    )
    .unwrap();
    crate::paths::with_home(&home, || {
        let tables = registry::tables_in(&crate::config::dir());
        let out = read_all(&tables);
        assert!(
            out.findings
                .iter()
                .any(|f| f.kind == FindingKind::SecretInPlaintext),
            "the file's credential is still a finding"
        );
        let skill = out
            .skills
            .iter()
            .find(|skill| skill.name == "leaky-description")
            .expect("the skill row");
        assert_eq!(
            skill.description,
            Some(crate::secrets::REDACTED.to_string())
        );
        let json = serde_json::to_string(skill).unwrap();
        assert!(!json.contains(token), "{json}");
    });
    let _ = fs::remove_dir_all(&home);
}

/// Bionic's bundled skill copy is reported as a built-in, apart from a user
/// skill installed in the shared `~/.lmstudio/skills` folder.
#[test]
fn a_bionic_builtin_and_the_shared_lmstudio_skill_are_reported_apart() {
    let home = std::env::temp_dir().join(format!("atb-skills-bionic-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    write_skill(
        &home.join(".lmstudio/apps/bionic/.internal/skills/bionic-builtin"),
        "bionic-builtin",
    );
    write_skill(&home.join(".lmstudio/skills/user-skill"), "user-skill");
    crate::paths::with_home(&home, || {
        let builtin = read_builtin();
        let row = builtin
            .skills
            .iter()
            .find(|skill| skill.name == "bionic-builtin")
            .expect("the Bionic built-in is reported");
        assert_eq!(row.agent, "bionic");
        assert_eq!(
            row.dir,
            "~/.lmstudio/apps/bionic/.internal/skills/bionic-builtin"
        );

        let tables = registry::tables_in(&crate::config::dir());
        let installed = read_all(&tables);
        assert!(
            !installed
                .skills
                .iter()
                .any(|skill| skill.name == "bionic-builtin"),
            "the built-in is not an installed copy"
        );
        let user = installed
            .skills
            .iter()
            .find(|skill| skill.name == "user-skill")
            .expect("the shared user skill");
        assert_eq!(user.owners, ["lmstudio"]);
        assert!(user.agents.iter().any(|agent| agent == "bionic"));
    });
    let _ = fs::remove_dir_all(&home);
}
