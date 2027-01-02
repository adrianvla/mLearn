//! What may be asked next: what the learner saved, what they answered, and what their plans name.
//! What was only in front of them is not in here unless a plan names it.
use crate::{ProfileStore, StorageError, plan};
use mlearn_core::{MaterialId, PlanGoal, history::LinkEnd};
use rusqlite::{Connection, params_from_iter, types::Value};
use std::collections::BTreeSet;

/// Something questions can be made about.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Candidate {
    /// What the learner saved, with the item it was made from.
    Material {
        package_id: String,
        item_id: Option<String>,
        material_id: MaterialId,
        revision: u32,
        /// A file of it is still on another device, so not everything about it can be asked.
        is_waiting: bool,
    },
    /// An item of a package that nothing is saved about.
    Item {
        package_id: String,
        item_id: String,
        /// Only this link of it, if the list names another one.
        link: Option<LinkEnd>,
    },
}

/// A plan in the names of the history.
#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub package_id: String,
    pub outcome_id: String,
    /// The end of its day here, in milliseconds.
    pub by: Option<i64>,
    pub items: BTreeSet<String>,
    pub links: BTreeSet<LinkEnd>,
}

/// The learner said that this item is never to be asked.
const EXCLUDED: &str = "EXISTS(SELECT 1 FROM capture_exclusions x
    WHERE x.package_id=o.package_id AND x.item_id=o.item_id AND x.excluded=1)";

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
        items: BTreeSet::new(),
        links: BTreeSet::new(),
    };
    for requirement in &outcome.requirements {
        let mut values = vec![
            Value::Text(goal.package_id.clone()),
            Value::Text(requirement.ability.clone()),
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
            "SELECT o.item_id,o.link FROM listed_abilities o
             WHERE o.package_id=?1 AND o.ability=?2 AND o.asked=1
               AND o.item_id IN ({}) AND NOT {EXCLUDED}",
            members.join(" UNION ")
        ))?;
        let mut rows = statement.query(params_from_iter(&values))?;
        while let Some(row) = rows.next()? {
            found.items.insert(row.get(0)?);
            found
                .links
                .insert(LinkEnd::parse(&row.get::<_, String>(1)?)?);
        }
    }
    Ok((!found.links.is_empty()).then_some(found))
}

/// The learner answered this Material, here or in another program.
const ANSWERED: &str = "(EXISTS(SELECT 1 FROM answered a WHERE a.item=o.id)
    OR EXISTS(SELECT 1 FROM copied c WHERE c.item=o.id))";

/// The items without a Material that may be asked, because they were answered or are unknown.
fn without_material() -> String {
    format!(
        "FROM known_links o
         WHERE o.asked=1 AND (o.answer IS NOT NULL OR o.now='unknown') AND NOT {EXCLUDED}
           AND NOT EXISTS(SELECT 1 FROM materials m
                WHERE m.package_id=o.package_id AND m.item_id=o.item_id)"
    )
}

fn is_without_card(db: &Connection, link: &str) -> Result<bool, StorageError> {
    let sql = format!(
        "SELECT EXISTS(SELECT 1 {} AND o.link=?1)",
        without_material()
    );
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
        others(db)?;
    }
    Ok(())
}

/// There are other candidates now.
fn others(db: &Connection) -> Result<(), StorageError> {
    let sql = "UPDATE collection_revision SET revision=revision+1 WHERE id=1";
    db.prepare_cached(sql)?.execute([])?;
    Ok(())
}

/// Changes an answer. It may have been the last one that said which word its link belongs to.
pub(crate) fn answer_changed(
    db: &Connection,
    id: &str,
    change: impl FnOnce() -> Result<(), StorageError>,
) -> Result<(), StorageError> {
    let mut links = db.prepare_cached("SELECT link FROM result WHERE id=?1")?;
    let links = links.query_map([id], |row| row.get::<_, String>(0))?;
    let mut before = Vec::new();
    for link in links {
        let link = link?;
        if is_without_card(db, &link)? {
            before.push(link);
        }
    }
    change()?;
    for link in before {
        if !is_without_card(db, &link)? {
            return others(db);
        }
    }
    Ok(())
}

/// A row of package, item and the link if it is another one than the list names.
fn item(row: &rusqlite::Row<'_>) -> Result<Candidate, StorageError> {
    let link: Option<String> = row.get(2)?;
    Ok(Candidate::Item {
        package_id: row.get(0)?,
        item_id: row.get(1)?,
        link: link.map(|link| LinkEnd::parse(&link)).transpose()?,
    })
}

impl ProfileStore {
    /// One Material for each item, and the items without one that were answered or are unknown.
    /// A Material the learner took out of Review takes its item with it. What was answered comes
    /// first, so that a long list starts with what may be fading.
    pub fn candidates(&self) -> Result<Vec<Candidate>, StorageError> {
        let mut found = self.saved(ANSWERED)?;
        let mut statement = self.connection.prepare(&format!(
            "SELECT DISTINCT o.package_id,o.item_id,iif(o.is_other,o.link,NULL) {} ORDER BY 1,2,3",
            without_material()
        ))?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            found.push(item(row)?);
        }
        found.extend(self.saved(&format!("NOT {ANSWERED}"))?);
        Ok(found)
    }

    /// Every item the learner answered or said something about, whether or not it may be asked
    /// again, by package.
    pub fn answered_items(&self) -> Result<Vec<Candidate>, StorageError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT o.package_id,o.item_id,NULL FROM materials o
             WHERE o.item_id IS NOT NULL AND {ANSWERED}
             UNION
             SELECT o.package_id,o.item_id,iif(o.is_other,o.link,NULL) FROM known_links o
             WHERE o.answer IS NOT NULL OR o.said IS NOT NULL
             ORDER BY 1,2,3"
        ))?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(item(row)?);
        }
        Ok(found)
    }

    fn saved(&self, which: &str) -> Result<Vec<Candidate>, StorageError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT o.package_id,o.item_id,o.id,o.revision,EXISTS(SELECT 1 FROM material_assets r
                JOIN awaited_media w ON w.id=r.media_id WHERE r.material_id=o.id) FROM materials o
             WHERE o.excluded=0 AND NOT {EXCLUDED} AND {which}
               AND (o.item_id IS NULL OR o.id=(SELECT min(same.id) FROM materials same
                    WHERE same.package_id=o.package_id AND same.item_id=o.item_id
                      AND same.excluded=0))
             ORDER BY o.id"
        ))?;
        let saved = statement.query_map([], |row| {
            Ok(Candidate::Material {
                package_id: row.get(0)?,
                item_id: row.get(1)?,
                material_id: MaterialId(row.get(2)?),
                revision: row.get(3)?,
                is_waiting: row.get(4)?,
            })
        })?;
        Ok(saved.collect::<Result<_, _>>()?)
    }

    /// The learner said that this item is never to be asked.
    pub fn is_excluded(&self, package: &str, item: &str) -> Result<bool, StorageError> {
        let sql = "SELECT EXISTS(SELECT 1 FROM capture_exclusions
            WHERE package_id=?1 AND item_id=?2 AND excluded=1)";
        let mut statement = self.connection.prepare_cached(sql)?;
        Ok(statement.query_row([package, item], |row| row.get(0))?)
    }

    /// Changes with every Material, exclusion, prepared list and plan, and whenever a word without
    /// a Material starts or stops being something to ask.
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
