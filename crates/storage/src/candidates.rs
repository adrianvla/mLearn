//! What may be asked next: the learner's cards, what they answered, and what their plans name.
//! What was only in front of them is not in here unless a plan names it.
use crate::{ProfileStore, StorageError, plan};
use mlearn_core::{MaterialId, PlanGoal, history::LinkEnd};
use rusqlite::{Connection, params_from_iter, types::Value};
use std::collections::BTreeSet;

/// Something questions can be made about.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Candidate {
    /// The learner's own card, with the item it was made from.
    Card {
        package_id: String,
        target_id: Option<String>,
        material_id: MaterialId,
        revision: u32,
        /// A file of it is still on another device, so not everything about it can be asked.
        is_waiting: bool,
    },
    /// An item of a package without a card.
    Item {
        package_id: String,
        target_id: String,
    },
}

/// A plan in the names of the history.
#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub package_id: String,
    pub outcome_id: String,
    /// The end of its day here, in milliseconds.
    pub by: Option<i64>,
    pub targets: BTreeSet<String>,
    pub links: BTreeSet<LinkEnd>,
}

/// The learner said that this item is never to be asked.
const EXCLUDED: &str = "EXISTS(SELECT 1 FROM capture_exclusions x
    WHERE x.package_id=o.package_id AND x.target_id=o.target_id AND x.excluded=1)";

fn planned(db: &Connection, goal: &PlanGoal) -> Result<Option<Planned>, StorageError> {
    let (_, description, outcome) = match plan::outcome(db, &goal.package_id, &goal.outcome_id) {
        Ok(found) => found,
        // Its list is not prepared yet, or this release has no such outcome.
        Err(StorageError::Invalid(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut found = Planned {
        package_id: goal.package_id.clone(),
        outcome_id: goal.outcome_id.clone(),
        by: match &goal.deadline {
            Some(day) => {
                db.query_row("SELECT unixepoch(?1,'+1 day','utc')*1000", [day], |row| {
                    row.get(0)
                })?
            }
            None => None,
        },
        targets: BTreeSet::new(),
        links: BTreeSet::new(),
    };
    for requirement in &outcome.requirements {
        let mut values = vec![
            Value::Text(goal.package_id.clone()),
            Value::Text(requirement.capability.clone()),
        ];
        let groups = outcome.groups.iter().filter(|group| {
            goal.groups.contains(&group.id) && requirement.groups.contains(&group.id)
        });
        let members: Vec<_> = groups
            .filter_map(|group| plan::members(&description, group, &mut values).ok())
            .collect();
        if members.is_empty() {
            continue;
        }
        let mut statement = db.prepare(&format!(
            "SELECT o.target_id,o.link FROM collection_capabilities o
             WHERE o.package_id=?1 AND o.capability=?2 AND o.asked=1
               AND o.target_id IN ({}) AND NOT {EXCLUDED}",
            members.join(" UNION ")
        ))?;
        let mut rows = statement.query(params_from_iter(&values))?;
        while let Some(row) = rows.next()? {
            found.targets.insert(row.get(0)?);
            found
                .links
                .insert(LinkEnd::parse(&row.get::<_, String>(1)?)?);
        }
    }
    Ok((!found.links.is_empty()).then_some(found))
}

/// The learner answered this card, here or in another program.
const ANSWERED: &str = "(EXISTS(SELECT 1 FROM answered a WHERE a.item=o.id)
    OR EXISTS(SELECT 1 FROM copied c WHERE c.item=o.id))";

/// The items without a card that may be asked, because they were answered or are unknown.
fn without_card() -> String {
    format!(
        "FROM state s JOIN collection_capabilities o ON o.link=s.link
         WHERE o.asked=1 AND (s.answer IS NOT NULL OR s.now='unknown') AND NOT {EXCLUDED}
           AND NOT EXISTS(SELECT 1 FROM materials m
                WHERE m.package_id=o.package_id AND m.target_id=o.target_id)"
    )
}

fn is_without_card(db: &Connection, link: &str) -> Result<bool, StorageError> {
    let sql = format!("SELECT EXISTS(SELECT 1 {} AND s.link=?1)", without_card());
    let mut statement = db.prepare_cached(&sql)?;
    Ok(statement.query_row([link], |row| row.get(0))?)
}

/// Changes what is known about a link, and the mark if that makes other candidates.
pub(crate) fn marked(
    db: &Connection,
    link: &str,
    change: impl FnOnce() -> Result<(), StorageError>,
) -> Result<(), StorageError> {
    let before = is_without_card(db, link)?;
    change()?;
    if is_without_card(db, link)? != before {
        let sql = "UPDATE collection_revision SET revision=revision+1 WHERE id=1";
        db.prepare_cached(sql)?.execute([])?;
    }
    Ok(())
}

impl ProfileStore {
    /// One card for each item, and the items without a card that were answered or are unknown.
    /// A card the learner took out of Review takes its item with it. What was answered comes
    /// first, so that a long list starts with what may be fading.
    pub fn candidates(&self) -> Result<Vec<Candidate>, StorageError> {
        let mut found = self.cards(ANSWERED)?;
        let mut statement = self.connection.prepare(&format!(
            "SELECT DISTINCT o.package_id,o.target_id {} ORDER BY o.package_id,o.target_id",
            without_card()
        ))?;
        let items = statement.query_map([], |row| {
            Ok(Candidate::Item {
                package_id: row.get(0)?,
                target_id: row.get(1)?,
            })
        })?;
        for item in items {
            found.push(item?);
        }
        found.extend(self.cards(&format!("NOT {ANSWERED}"))?);
        Ok(found)
    }

    /// Every item the learner answered or said something about, whether or not it may be asked
    /// again, by package.
    pub fn answered_items(&self) -> Result<Vec<(String, String)>, StorageError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT o.package_id,o.target_id FROM materials o
             WHERE o.target_id IS NOT NULL AND {ANSWERED}
             UNION
             SELECT o.package_id,o.target_id FROM state s
             JOIN collection_capabilities o ON o.link=s.link
             WHERE s.answer IS NOT NULL OR s.said IS NOT NULL
             ORDER BY 1,2"
        ))?;
        let items = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(items.collect::<Result<_, _>>()?)
    }

    fn cards(&self, which: &str) -> Result<Vec<Candidate>, StorageError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT o.package_id,o.target_id,o.id,o.revision,EXISTS(SELECT 1 FROM material_assets r
                JOIN awaited_media w ON w.id=r.media_id WHERE r.material_id=o.id) FROM materials o
             WHERE o.excluded=0 AND NOT {EXCLUDED} AND {which}
               AND (o.target_id IS NULL OR o.id=(SELECT min(same.id) FROM materials same
                    WHERE same.package_id=o.package_id AND same.target_id=o.target_id
                      AND same.excluded=0))
             ORDER BY o.id"
        ))?;
        let cards = statement.query_map([], |row| {
            Ok(Candidate::Card {
                package_id: row.get(0)?,
                target_id: row.get(1)?,
                material_id: MaterialId(row.get(2)?),
                revision: row.get(3)?,
                is_waiting: row.get(4)?,
            })
        })?;
        Ok(cards.collect::<Result<_, _>>()?)
    }

    /// The learner said that this item is never to be asked.
    pub fn is_excluded(&self, package: &str, target: &str) -> Result<bool, StorageError> {
        let sql = "SELECT EXISTS(SELECT 1 FROM capture_exclusions
            WHERE package_id=?1 AND target_id=?2 AND excluded=1)";
        let mut statement = self.connection.prepare_cached(sql)?;
        Ok(statement.query_row([package, target], |row| row.get(0))?)
    }

    /// Changes with every card, exclusion, prepared list and plan, and whenever a word without a
    /// card starts or stops being something to ask.
    pub fn candidate_mark(&self) -> Result<i64, StorageError> {
        Ok(self.connection.query_row(
            "SELECT revision FROM collection_revision WHERE id=1",
            [],
            |row| row.get(0),
        )?)
    }

    /// The plans whose lists are ready, with every link they name.
    pub fn planned(&self) -> Result<Vec<Planned>, StorageError> {
        let goals = self.plan_goals()?;
        let found = goals.iter().map(|goal| planned(&self.connection, goal));
        found.filter_map(Result::transpose).collect()
    }
}
