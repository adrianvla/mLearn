//! Plan scopes and assessments over the current prepared catalog of an installed package.
use crate::{
    Runtime,
    execution::Failure,
    review::{now, storage_failure},
};
use mlearn_core::{AssessmentDraw, AssessmentQuery, Request, Response, ReviewMode};

impl Runtime {
    fn current_catalog(&self, package_id: &str) -> Result<(), Failure> {
        let package = self
            .installed
            .get(package_id)
            .ok_or_else(|| Failure::Operation("Language package unavailable".into()))?;
        let revision = package.revision()?;
        if self
            .store
            .collection_catalog_revision(package_id)
            .map_err(storage_failure)?
            .as_deref()
            != Some(revision.as_str())
        {
            return Err(Failure::Operation(
                "Language package changed; prepare its current Knowledge catalog".into(),
            ));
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
            .map_err(storage_failure)?;
        self.validate_target_practice(&ReviewMode::assessment_items(sections), &[])
    }

    pub(crate) fn plan(&mut self, request: Request) -> Result<Response, Failure> {
        match request {
            Request::PlanGoals => Ok(Response::PlanGoals {
                goals: self.store.plan_goals().map_err(storage_failure)?,
            }),
            Request::SavePlanGoal { command } => {
                self.current_catalog(&command.goal.package_id)?;
                Ok(Response::PlanGoal {
                    goal: self.store.save_plan_goal(&command).map_err(storage_failure)?,
                })
            }
            Request::RemovePlanGoal {
                command_id,
                package_id,
                outcome_id,
            } => {
                self.store
                    .remove_plan_goal(&command_id, &package_id, &outcome_id)
                    .map_err(storage_failure)?;
                Ok(Response::PlanGoals {
                    goals: self.store.plan_goals().map_err(storage_failure)?,
                })
            }
            Request::PlanCoverage { goal } => {
                self.current_catalog(&goal.package_id)?;
                Ok(Response::PlanCoverage {
                    coverage: self.store.plan_coverage(&goal).map_err(storage_failure)?,
                })
            }
            Request::PrepareAssessment { query } => {
                self.current_catalog(&query.package_id)?;
                let package = &self.installed[&query.package_id];
                if !package
                    .manifest
                    .capabilities
                    .iter()
                    .any(|id| id == "learning.probes.v2")
                {
                    return Err(Failure::Operation(
                        "Package does not support assessment tasks".into(),
                    ));
                }
                Ok(Response::Assessment {
                    sections: self
                        .store
                        .prepare_assessment(&query)
                        .map_err(storage_failure)?,
                })
            }
            Request::AssessmentResult { session_id } => Ok(Response::AssessmentResult {
                result: self
                    .store
                    .assessment_result(&session_id, now()?)
                    .map_err(storage_failure)?,
            }),
            _ => Err(Failure::Operation("Invalid Plan request".into())),
        }
    }
}
