//! Skill copies, where each one resolves, and the drift state.

use crate::out::*;
use atb_core::edit;
use atb_core::model::Skill;
use atb_core::scan;
use atb_core::skills;

/// The `skills` flags as clap parsed them. The listing path reads `agent`; the
/// edit paths name one copy by the path the panel shows.
pub(crate) struct Args {
    pub agent: Option<String>,
    pub delete: Option<String>,
    pub unlink: Option<String>,
    pub show: Option<String>,
    pub verify: Option<String>,
    pub verify_all: bool,
    pub apply: bool,
}

pub(crate) fn run(args: Args, json: bool, p: &Paint) -> i32 {
    let Args {
        agent,
        delete,
        unlink,
        show,
        verify,
        verify_all,
        apply,
    } = args;

    let verbs = [
        delete.is_some(),
        unlink.is_some(),
        show.is_some(),
        verify.is_some(),
        verify_all,
    ]
    .iter()
    .filter(|given| **given)
    .count();
    if verbs > 1 {
        eprintln!(
            "atb: --delete, --unlink, --show, --verify and --verify-all are mutually exclusive"
        );
        return 3;
    }
    // `--apply` writes a plan this command made; without a verb there is none.
    if verbs == 0 && apply {
        eprintln!("atb: --apply needs --delete or --unlink");
        return 3;
    }
    if let Some(path) = show.as_deref() {
        return show_skill(path, json, p);
    }
    if let Some(path) = verify.as_deref() {
        return verify_skill(path, json, p);
    }
    if verify_all {
        return verify_every(json, p);
    }
    if let Some(path) = delete.as_deref() {
        return edit_skill(path, false, apply, json, p);
    }
    if let Some(path) = unlink.as_deref() {
        return edit_skill(path, true, apply, json, p);
    }

    let snap = scan::scan();
    let filtered = agent.is_some();
    let skills: Vec<&Skill> = snap
        .skills
        .iter()
        .filter(|s| {
            agent
                .as_deref()
                .map(|a| s.agents.iter().any(|x| x == a))
                .unwrap_or(true)
        })
        .collect();

    // Skills a vendor ships with its agent. Read and printed apart from the
    // inventory: they are not installed, so they carry no state and no count.
    let built_in: Vec<&atb_core::model::BuiltInSkill> = snap
        .built_in_skills
        .iter()
        .filter(|s| agent.as_deref().map(|a| s.agent == a).unwrap_or(true))
        .collect();

    if json {
        emit_json(&serde_json::json!({
            "skills": snap.skills,
            "built_in_skills": snap.built_in_skills,
            "filtered": filtered,
        }));
        return 0;
    }

    if skills.is_empty() && built_in.is_empty() {
        println!("{}", p.dim("No skills found in any probed location."));
        return 0;
    }

    if skills.is_empty() {
        println!(
            "{}",
            p.dim("No installed skills; the agents below ship their own.")
        );
    }

    let rows: Vec<Vec<String>> = skills
        .iter()
        .map(|s| {
            let state = match s.state {
                atb_core::model::SkillState::Shared => "shared",
                atb_core::model::SkillState::Duplicate => "duplicate",
                atb_core::model::SkillState::Drift => "drift",
                atb_core::model::SkillState::Single => "single",
            };
            let mark = match s.state {
                atb_core::model::SkillState::Drift => p.amber("⚠"),
                atb_core::model::SkillState::Duplicate => p.amber("◐"),
                _ => p.ok("●"),
            };
            // An app can switch a skill off in its own settings without removing
            // it: the row stays, and says where it is off.
            let off = if s.disabled_in.is_empty() {
                String::new()
            } else {
                let names: Vec<&str> = s
                    .disabled_in
                    .iter()
                    .map(|id| {
                        atb_core::registry::agent(id)
                            .map(|a| a.name)
                            .unwrap_or(id.as_str())
                    })
                    .collect();
                format!(" · off in {}", names.join(", "))
            };
            // What the record says about the files, beside the state, not as a
            // state: the skill still loads. `unverified` is the record's gap,
            // not a claim that the files match.
            let checked = match s.install_check {
                Some(atb_core::model::InstallCheck::Changed) => " · changed",
                Some(atb_core::model::InstallCheck::Unverified) => " · unverified",
                _ => "",
            };
            vec![
                mark,
                s.name.clone(),
                format!("{state}{off}{checked}"),
                places_cell(&s.copies),
                s.copies.len().to_string(),
                s.agents.len().to_string(),
                s.copies
                    .first()
                    .map(|c| c.real_path.clone())
                    .unwrap_or_default(),
            ]
        })
        .collect();
    if !skills.is_empty() {
        table(
            &rows,
            &[
                "",
                "skill",
                "state",
                "place",
                "copies",
                "agents",
                "real path",
            ],
            p,
            &[],
        );
    }

    if !built_in.is_empty() {
        println!();
        println!(
            "{}",
            p.dim("Built in · shipped with the agent, not installed by you")
        );
        let rows: Vec<Vec<String>> = built_in
            .iter()
            .map(|s| {
                vec![
                    s.name.clone(),
                    atb_core::registry::agent(&s.agent)
                        .map(|a| a.name)
                        .unwrap_or(s.agent.as_str())
                        .to_string(),
                    s.bytes.to_string(),
                    s.dir.clone(),
                ]
            })
            .collect();
        table(&rows, &["skill", "agent", "bytes", "address"], p, &[]);
    }
    0
}

/// `--verify`: fetch the upstream tree the install record names and compare it
/// with the shared-hub copy. Read-only: no file, backup or journal entry is
/// written, and the network is touched only by this explicit flag.
fn verify_skill(path: &str, json: bool, p: &Paint) -> i32 {
    let check = match skills::verify(path) {
        Ok(check) => check,
        Err(error) => {
            eprintln!("atb: {error}");
            return 3;
        }
    };
    if json {
        emit_json(&check);
        return check.state.exit_code();
    }

    let tree: String = check.tree.chars().take(10).collect();
    match check.state {
        skills::VerifyState::Match => {
            println!(
                "{} {} · {} · tree {} · {} {} match",
                p.ok("●"),
                check.name,
                check.source,
                tree,
                check.compared,
                files_word(check.compared)
            );
            for difference in &check.changed {
                println!(
                    "   {}  {}",
                    difference.path,
                    difference_words(&difference.kinds)
                );
            }
        }
        skills::VerifyState::Changed => {
            println!(
                "{} {} · {} · tree {} · {} of {} files differ",
                p.amber("⚠"),
                check.name,
                check.source,
                tree,
                // Files that differ in a way that counts, plus missing and
                // extra: a formatting-only file is named below but not counted.
                check.differing,
                check.compared + check.missing.len() + check.extra.len()
            );
            for difference in &check.changed {
                println!(
                    "   {}  {}",
                    difference.path,
                    difference_words(&difference.kinds)
                );
            }
            for path in &check.missing {
                println!("   {path}  missing from the copy");
            }
            for path in &check.extra {
                println!("   {path}  not in the source tree");
            }
        }
        skills::VerifyState::Unknown => println!(
            "{} {} · not checked: {}",
            p.dim("○"),
            check.name,
            check.reason.unwrap_or_default()
        ),
    }
    check.state.exit_code()
}

fn files_word(count: usize) -> &'static str {
    if count == 1 {
        "file"
    } else {
        "files"
    }
}

/// Every way one file differs, in one phrase, so a file that changed in two
/// ways is not named once and then again on the next run.
fn difference_words(kinds: &[skills::verify::DifferenceKind]) -> String {
    kinds
        .iter()
        .copied()
        .map(difference_word)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The word for one kind of difference, so the single and the all-records
/// views cannot describe the same thing two ways.
fn difference_word(kind: skills::verify::DifferenceKind) -> &'static str {
    match kind {
        skills::verify::DifferenceKind::Content => "content differs",
        skills::verify::DifferenceKind::LineEndings => "line endings only",
        skills::verify::DifferenceKind::Whitespace => "whitespace only",
        skills::verify::DifferenceKind::Mode => "executable bit differs",
        skills::verify::DifferenceKind::Kind => "file where the source has a link",
    }
}

/// `--verify-all`: one pass over every install record.
fn verify_every(json: bool, p: &Paint) -> i32 {
    let checks = skills::verify_all();
    if json {
        emit_json(&checks);
        return every_code(&checks);
    }
    if checks.is_empty() {
        println!(
            "{}",
            p.dim("No skill has an install record: nothing names an upstream tree.")
        );
        return 0;
    }

    for check in &checks {
        match check.state {
            skills::VerifyState::Match => {
                println!(
                    "{} {} · match · {} {}",
                    p.ok("●"),
                    check.name,
                    check.compared,
                    files_word(check.compared)
                );
                for difference in &check.changed {
                    println!(
                        "   {}  {}",
                        difference.path,
                        difference_words(&difference.kinds)
                    );
                }
            }
            skills::VerifyState::Changed => {
                println!("{} {} · changed", p.amber("⚠"), check.name);
                for difference in &check.changed {
                    println!(
                        "   {}  {}",
                        difference.path,
                        difference_words(&difference.kinds)
                    );
                }
                for path in &check.missing {
                    println!("   {path}  missing from the copy");
                }
                for path in &check.extra {
                    println!("   {path}  not in the source tree");
                }
            }
            skills::VerifyState::Unknown => println!(
                "{} {} · not checked: {}",
                p.dim("○"),
                check.name,
                check.reason.clone().unwrap_or_default()
            ),
        }
    }

    let count = |state| checks.iter().filter(|check| check.state == state).count();
    println!();
    println!(
        "{}",
        p.dim(&format!(
            "{} records · {} match · {} changed · {} not checked",
            checks.len(),
            count(skills::VerifyState::Match),
            count(skills::VerifyState::Changed),
            count(skills::VerifyState::Unknown),
        ))
    );
    every_code(&checks)
}

/// The aggregate policy lives in the core, beside the per-check code.
fn every_code(checks: &[skills::InstallVerification]) -> i32 {
    skills::verify::every_exit_code(checks.iter().map(|check| check.state))
}

/// Print one skill's SKILL.md as the panel's viewer shows it: the frontmatter
/// fields, then the markdown body. JSON keeps the parsed shape for scripting.
fn show_skill(path: &str, json: bool, p: &Paint) -> i32 {
    let manifest = match atb_core::skills::read_manifest(path) {
        Ok(manifest) => manifest,
        Err(error) => {
            eprintln!("atb: {error}");
            return 3;
        }
    };
    if json {
        emit_json(&manifest);
        return 0;
    }

    println!("{}", p.bold(&manifest.name));
    println!("{}", p.dim(&manifest.file));
    if let Some(source) = &manifest.installed_from {
        let commit = source
            .commit
            .as_deref()
            .map(|commit| {
                let short: String = commit.chars().take(10).collect();
                format!(" @ {short}")
            })
            .unwrap_or_default();
        println!(
            "{}",
            p.dim(&format!("installed from {}{commit}", source.source))
        );
    }
    if !manifest.fields.is_empty() {
        println!();
        for field in &manifest.fields {
            println!("{} {}", p.dim(&format!("{}:", field.key)), field.value);
        }
    }
    println!();
    print!("{}", manifest.body);
    if !manifest.body.ends_with('\n') {
        println!();
    }
    0
}

/// Plan one removal and hand it to the shared preview: a delete takes the file
/// and every link to it, an unlink takes only the link.
fn edit_skill(path: &str, unlink: bool, apply: bool, json: bool, p: &Paint) -> i32 {
    let planned = if unlink {
        edit::plan_skill_unlink(path)
    } else {
        edit::plan_skill_delete(path)
    };
    match planned {
        Ok(plan) => crate::cmd::mcp::show_and_apply(plan, apply, json, p),
        Err(error) => {
            eprintln!("atb: {error}");
            3
        }
    }
}

/// Where a skill's copies resolve, in copy order and deduped — the terminal's
/// answer to the copy stamp, so a skill reached by a dozen links stays one row.
/// A broken link resolves nowhere, so it names itself instead.
fn places_cell(copies: &[atb_core::model::SkillCopy]) -> String {
    let mut places: Vec<&str> = Vec::new();
    for copy in copies {
        let place = match copy.place {
            Some(atb_core::model::CopyPlace::Hub) => "hub",
            Some(atb_core::model::CopyPlace::Config) => "config",
            Some(atb_core::model::CopyPlace::Outside) => "outside",
            None if copy.broken => "broken",
            None => continue,
        };
        if !places.contains(&place) {
            places.push(place);
        }
    }
    places.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_cell_names_every_copy_once() {
        use atb_core::model::{CopyPlace, SkillCopy};
        let copy = |place: Option<CopyPlace>, broken: bool| SkillCopy {
            dir: String::new(),
            real_path: String::new(),
            hash: String::new(),
            agents: vec![],
            owners: vec![],
            is_symlink: true,
            place,
            valid: true,
            problem: None,
            mismatch: false,
            disabled: false,
            broken,
            removable: false,
        };
        assert_eq!(
            places_cell(&[
                copy(Some(CopyPlace::Hub), false),
                copy(Some(CopyPlace::Config), false),
                copy(Some(CopyPlace::Config), false),
            ]),
            "hub, config"
        );
        // Copy order, not a ranking: the cell follows the list.
        assert_eq!(
            places_cell(&[
                copy(Some(CopyPlace::Config), false),
                copy(Some(CopyPlace::Hub), false),
            ]),
            "config, hub"
        );
        assert_eq!(
            places_cell(&[copy(Some(CopyPlace::Outside), false)]),
            "outside"
        );
        assert_eq!(
            places_cell(&[
                copy(None, true),
                copy(None, true),
                copy(Some(CopyPlace::Hub), false),
            ]),
            "broken, hub"
        );
    }
}
