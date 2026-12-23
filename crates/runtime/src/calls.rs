//! The five calls to a language package. Every answer is checked here, so nothing behind this
//! file sees one that breaks the contract of `mlearn_core::package`.
use crate::{execution::Failure, guest::LanguageWork};
use mlearn_core::{
    history::Refused,
    package::{
        AskPage, AskRequest, CheckRequest, CheckResult, Description, LinksPage, LinksRequest,
        Question, ReadPage, ReadRequest,
    },
};
use serde::{Serialize, de::DeserializeOwned};

fn broken(refused: &Refused) -> Failure {
    Failure::Operation(format!(
        "The language package gave a wrong answer: {refused}"
    ))
}

impl LanguageWork {
    fn call<T: DeserializeOwned>(&self, call: &str, input: impl Serialize) -> Result<T, Failure> {
        let input =
            serde_json::to_value(input).map_err(|error| Failure::Operation(error.to_string()))?;
        serde_json::from_value(self.invoke(call, input)?)
            .map_err(|error| Failure::Operation(error.to_string()))
    }

    pub(super) fn describe(&self) -> Result<Description, Failure> {
        let language: Description = self.call("describe", ())?;
        language.check().map_err(|refused| broken(&refused))?;
        let package = &self.package.manifest.id;
        if let Some(catalog) = &language.catalog {
            catalog.validate(package).map_err(Failure::Operation)?;
        }
        Ok(language)
    }

    pub(super) fn links(
        &self,
        language: &Description,
        request: &LinksRequest,
    ) -> Result<LinksPage, Failure> {
        let page: LinksPage = self.call("links", request)?;
        page.check(language).map_err(|refused| broken(&refused))?;
        Ok(page)
    }

    pub(super) fn read(
        &self,
        language: &Description,
        request: &ReadRequest,
    ) -> Result<ReadPage, Failure> {
        let page: ReadPage = self.call("read", request)?;
        page.check(language, request)
            .map_err(|refused| broken(&refused))?;
        Ok(page)
    }

    pub(super) fn ask(&self, request: &AskRequest) -> Result<AskPage, Failure> {
        let page: AskPage = self.call("ask", request)?;
        page.check(request).map_err(|refused| broken(&refused))?;
        Ok(page)
    }

    pub(super) fn check(
        &self,
        question: &Question,
        request: &CheckRequest,
    ) -> Result<CheckResult, Failure> {
        let result: CheckResult = self.call("check", request)?;
        result.check(question).map_err(|refused| broken(&refused))?;
        Ok(result)
    }
}
