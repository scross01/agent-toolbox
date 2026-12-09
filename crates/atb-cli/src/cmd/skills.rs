//! Skill copies, where each one resolves, and the drift state.

use crate::out::*;
use atb_core::model::Skill;
use atb_core::scan;

pub(crate) fn run(agent: Option<String>, json: bool, p: &Paint) -> i32 {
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

    if json {
        emit_json(&serde_json::json!({
            "skills": snap.skills,
            "filtered": filtered,
        }));
        return 0;
    }

    if skills.is_empty() {
        println!("{}", p.dim("No skills found in any probed location."));
        return 0;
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
            vec![
                mark,
                s.name.clone(),
                format!("{state}{off}"),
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
    0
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
