//! Plan scopes and assessments over the current prepared catalog of an installed package.
use crate::{
    Runtime,
    execution::{Failure, declined},
    review::now,
};
use mlearn_core::{
    AssessmentDraw, AssessmentQuery, Failure as Told, Request, Response, SessionMode,
};

impl Runtime {
    fn current_catalog(&self, package_id: &str) -> Result<(), Failure> {
        let package = self.installed.get(package_id).ok_or(Told::NO_PACKAGE)?;
        let revision = package.revision()?;
        if self
            .store
            .item_list_revision(package_id)
            .map_err(declined)?
            .as_deref()
            != Some(revision.as_str())
        {
            return Err(Told::PACKAGE_CHANGED.into());
        }
        Ok(())
    }

    pub(crate) fn validate_assessment(
        &self,
        query: &AssessmentQuery,
        sections: &[AssessmentDraw],
    ) -> Result<(), Failure> {
        self.current_catalog(&query.package_id)?;
        self.store
            .validate_assessment(query, sections)
            .map_err(declined)?;
        self.validate_item_practice(&SessionMode::assessment_items(sections), &[])
    }

    pub(crate) fn plan(&mut self, request: Request) -> Result<Response, Failure> {
        match request {
            Request::PlanGoals => Ok(Response::PlanGoals {
                goals: self.store.plan_goals().map_err(declined)?,
            }),
            Request::SavePlanGoal { command } => {
                self.current_catalog(&command.goal.package_id)?;
                Ok(Response::PlanGoal {
                    goal: self.store.save_plan_goal(&command).map_err(declined)?,
                })
            }
            Request::RemovePlanGoal {
                command_id,
                package_id,
                outcome_id,
            } => {
                self.store
                    .remove_plan_goal(&command_id, &package_id, &outcome_id)
                    .map_err(declined)?;
                Ok(Response::PlanGoals {
                    goals: self.store.plan_goals().map_err(declined)?,
                })
            }
            Request::PlanCoverage { goal } => {
                self.current_catalog(&goal.package_id)?;
                Ok(Response::PlanCoverage {
                    coverage: self.store.plan_coverage(&goal).map_err(declined)?,
                })
            }
            Request::PrepareAssessment { query } => {
                self.current_catalog(&query.package_id)?;
                let package = &self.installed[&query.package_id];
                if !package.manifest.capabilities.iter().any(|id| id == "ask") {
                    return Err(Failure::Operation(
                        "Package does not support assessment tasks".into(),
                    ));
                }
                Ok(Response::Assessment {
                    sections: self.store.prepare_assessment(&query).map_err(declined)?,
                })
            }
            Request::AssessmentResult { session_id } => Ok(Response::AssessmentResult {
                result: self
                    .store
                    .assessment_result(&session_id, now()?)
                    .map_err(declined)?,
            }),
            _ => Err(Failure::Operation("Invalid Plan request".into())),
        }
    }
}
