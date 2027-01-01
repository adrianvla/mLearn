//! The eight calls to a language package. Every answer is checked here, so nothing behind this
//! file sees one that breaks the contract of `mlearn_core::package`.
use crate::{execution::Failure, guest::LanguageWork};
use mlearn_core::{
    history::Refused,
    package::{
        AskPage, AskRequest, CheckRequest, CheckResult, Description, LinksPage, LinksRequest,
        MatchPage, MatchRequest, ReadPage, ReadRequest, SamplePage, SampleRequest,
        TypedPage, TypedRequest,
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
        if self.package.manifest.writing != language.writing {
            return Err(Failure::Operation(
                "The manifest of the language package and its description name different writings".into(),
            ));
        }
        let package = &self.package.manifest.id;
        crate::language::check_display(package, &language.level_scales, &language.text_coloring)?;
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
        let in_list = matches!(request, LinksRequest::Page { .. });
        page.check(language, in_list)
            .map_err(|refused| broken(&refused))?;
        for item in &page.items {
            let title = item.shown.first().map_or("", |shown| &shown.v);
            let package = &self.package.manifest.id;
            crate::linguistic::validate(&item.presentation, title, package)?;
        }
        self.package.items.renamed(&page.items)?;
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
        page.check(&*self.language()?, request)
            .map_err(|refused| broken(&refused))?;
        Ok(page)
    }

    /// `asked` are the names of the parts of the question.
    pub(super) fn check<'a>(
        &self,
        asked: impl IntoIterator<Item = &'a str>,
        request: &CheckRequest,
    ) -> Result<CheckResult, Failure> {
        let result: CheckResult = self.call("check", request)?;
        result.check(asked).map_err(|refused| broken(&refused))?;
        Ok(result)
    }

    pub(super) fn sample(&self, request: &SampleRequest) -> Result<SamplePage, Failure> {
        let page: SamplePage = self.call("sample", request)?;
        page.check(request).map_err(|refused| broken(&refused))?;
        Ok(page)
    }

    pub(super) fn matched(&self, request: &MatchRequest) -> Result<MatchPage, Failure> {
        let page: MatchPage = self.call("match", request)?;
        page.check(request).map_err(|refused| broken(&refused))?;
        Ok(page)
    }

    pub(super) fn typed(&self, request: &TypedRequest) -> Result<TypedPage, Failure> {
        let page: TypedPage = self.call("typed", request)?;
        page.check().map_err(|refused| broken(&refused))?;
        Ok(page)
    }
}
