//! Authored writing-mode only. This is not a CSS layout or browser style engine.
use super::*;
mod declarations;
use cssparser::{
    AtRuleParser, ParseError, ParseErrorKind, Parser, ParserInput, ParserState,
    QualifiedRuleParser, StyleSheetParser, Token,
};
use declarations::declarations;
use xml::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WritingMode {
    HorizontalTb,
    VerticalRl,
    VerticalLr,
}

#[derive(Default)]
pub(super) struct Styles {
    rules: Vec<SharedRule>,
}
/// Rules are shared, never deep-copied, when a cached sheet is reused.
type SharedRule = std::rc::Rc<Rule>;
struct Rule {
    selector: Selector,
    mode: WritingMode,
    important: bool,
}
#[derive(Default, Clone)]
struct Selector {
    tag: Option<String>,
    ids: Vec<String>,
    classes: Vec<String>,
}
impl Selector {
    fn matches(&self, node: &Node) -> bool {
        self.tag.as_ref().is_none_or(|tag| node.name == *tag)
            && self.ids.iter().all(|id| node.attrs.get("id") == Some(id))
            && self.classes.iter().all(|class| {
                node.attrs
                    .get("class")
                    .is_some_and(|value| value.split_whitespace().any(|value| value == class))
            })
    }
    fn specificity(&self) -> (usize, usize, usize) {
        (
            self.ids.len(),
            self.classes.len(),
            usize::from(self.tag.is_some()),
        )
    }
}
fn selector(input: &mut Parser<'_, '_>) -> Option<Selector> {
    let mut value = Selector::default();
    while let Ok(token) = input.next_including_whitespace().cloned() {
        if value.ids.len().saturating_add(value.classes.len()) > 16 {
            return None;
        }
        match token {
            Token::Ident(tag) if value.tag.is_none() => value.tag = Some(tag.to_string()),
            Token::Delim('*') if value.tag.is_none() => {}
            Token::IDHash(id) => value.ids.push(id.to_string()),
            Token::Delim('.') => value.classes.push(input.expect_ident().ok()?.to_string()),
            Token::WhiteSpace(_) if input.is_exhausted() => {}
            _ => return None,
        }
    }
    Some(value)
}
/// Stylesheets parsed once per book: chapters share sheets, so each sheet is decoded
/// and flattened (imports first, as in the cascade) once, within one book-wide budget.
pub(super) struct StyleCache {
    /// Only complete flattenings: a result cut short by an import cycle depends on
    /// the path that reached it and must not be reused from another chapter.
    flattened: std::collections::HashMap<String, Vec<SharedRule>>,
    /// Results for sheets linked from chapters. Entered with no ancestry, a linked
    /// sheet's result (cycles included) depends on that sheet alone.
    linked: std::collections::HashMap<String, Vec<SharedRule>>,
    /// Distinct sheet files decoded across the book.
    decoded: std::collections::HashSet<String>,
    unreadable: std::collections::HashSet<String>,
    /// Linked or imported sheets that were absent, reported once per book (bounded).
    missing: BTreeSet<String>,
    bytes: usize,
    /// Rules copied out of sheets (cache reuse included), bounded across the book.
    materialized: usize,
    control: ParseControl,
}
impl StyleCache {
    pub(super) fn new(control: ParseControl) -> Self {
        Self {
            flattened: Default::default(),
            linked: Default::default(),
            decoded: Default::default(),
            unreadable: Default::default(),
            missing: BTreeSet::new(),
            bytes: 0,
            materialized: 0,
            control,
        }
    }
    fn skip(&mut self, sheet: &str) {
        if self.missing.len() < 64 {
            self.missing.insert(sheet.to_owned());
        }
    }
    pub(super) fn take_missing(&mut self) -> BTreeSet<String> {
        std::mem::take(&mut self.missing)
    }
    fn charge(&mut self, rules: usize) -> Result<(), Error> {
        self.materialized = self.materialized.saturating_add(rules);
        check(self.materialized, 65_536, "CSS rule work")
    }
    fn linked_sheet(
        &mut self,
        path: &str,
        archive: &archive::Archive<'_>,
    ) -> Result<Vec<SharedRule>, Error> {
        if let Some(count) = self.linked.get(path).map(Vec::len) {
            self.charge(count)?;
            return Ok(self.linked[path].clone());
        }
        let (rules, _) = self.sheet(path, archive, &mut Vec::new())?;
        // Only packaged sheets are remembered (at most the archive's entries); a
        // missing link is a cheap map miss on every visit.
        if archive.contains(path) {
            self.charge(rules.len())?;
            self.linked.insert(path.to_owned(), rules.clone());
        }
        Ok(rules)
    }
    /// A sheet outside the package or missing from it cannot be applied by any reading
    /// system; it is skipped like a browser skips it, not a book failure. Returns the
    /// rules and whether an import cycle was cut beneath this sheet.
    fn sheet(
        &mut self,
        path: &str,
        archive: &archive::Archive<'_>,
        ancestry: &mut Vec<String>,
    ) -> Result<(Vec<SharedRule>, bool), Error> {
        self.control.check()?;
        if let Some(count) = self.flattened.get(path).map(Vec::len) {
            self.charge(count)?;
            return Ok((self.flattened[path].clone(), false));
        }
        if ancestry.iter().any(|ancestor| ancestor == path) {
            return Ok((Vec::new(), true));
        }
        if self.unreadable.contains(path) {
            return Ok((Vec::new(), false));
        }
        // A missing sheet is a cheap map miss and is not remembered. A present one is
        // inflated under the archive limits (their failures end the parse); a non-UTF-8
        // sheet is validated once, not on every import.
        if !archive.contains(path) {
            self.skip(path);
            return Ok((Vec::new(), false));
        }
        let Ok(source) = String::from_utf8(archive.read(path)?) else {
            self.unreadable.insert(path.to_owned());
            return Ok((Vec::new(), false));
        };
        if self.decoded.insert(path.to_owned()) {
            check(self.decoded.len(), 256, "CSS stylesheets")?;
        }
        ancestry.push(path.to_owned());
        let flattened = self.flatten(path, &source, archive, ancestry);
        ancestry.pop();
        let (rules, pruned) = flattened?;
        if !pruned {
            self.charge(rules.len())?;
            self.flattened.insert(path.to_owned(), rules.clone());
        }
        Ok((rules, pruned))
    }
    fn flatten(
        &mut self,
        path: &str,
        source: &str,
        archive: &archive::Archive<'_>,
        ancestry: &mut Vec<String>,
    ) -> Result<(Vec<SharedRule>, bool), Error> {
        // Reparses (cycles reached from different linked roots) are bounded by bytes.
        self.bytes = self.bytes.saturating_add(source.len());
        check(
            self.bytes,
            Limits::default().entry_bytes.saturating_mul(4),
            "CSS source bytes",
        )?;
        let mut flattened = Vec::new();
        let mut pruned = false;
        let mut input = ParserInput::new(source);
        for rule in StyleSheetParser::new(&mut Parser::new(&mut input), &mut Rules) {
            self.control.check()?;
            match rule {
                Ok(rules) => {
                    self.charge(rules.len())?;
                    flattened.extend(rules.into_iter().map(SharedRule::new));
                }
                Err((_, text))
                    if text
                        .trim_start()
                        .to_ascii_lowercase()
                        .starts_with("@import") =>
                {
                    let (target, applies) =
                        import_target(text).ok_or(Error::Unsupported("CSS stylesheet import"))?;
                    match (applies, archive::resolve(path, &target)) {
                        (true, Ok(imported)) => {
                            let (rules, cut) = self.sheet(&imported, archive, ancestry)?;
                            pruned |= cut;
                            flattened.extend(rules);
                        }
                        (true, Err(_)) => self.skip(&target),
                        (false, _) => {}
                    }
                }
                Err((error, text))
                    if matches!(error.kind, ParseErrorKind::Custom(()))
                        || text.to_ascii_lowercase().contains("writing-mode") =>
                {
                    return Err(Error::Unsupported("complex CSS writing-mode rule"));
                }
                Err(_) => {}
            }
            check(flattened.len(), 128, "writing-mode rules")?;
        }
        Ok((flattened, pruned))
    }
}
/// The archive path named by `@import "x"`, `@import url(x)` or `@import url("x")`, and
/// whether it applies on screen (no media list, or `all`/`screen`).
fn import_target(text: &str) -> Option<(String, bool)> {
    let mut input = ParserInput::new(text);
    let mut parser = Parser::new(&mut input);
    if !matches!(parser.next().ok()?, Token::AtKeyword(name) if name.eq_ignore_ascii_case("import"))
    {
        return None;
    }
    let target = match parser.next().ok()?.clone() {
        Token::QuotedString(value) | Token::UnquotedUrl(value) => value.to_string(),
        Token::Function(name) if name.eq_ignore_ascii_case("url") => parser
            .parse_nested_block(|input| {
                input
                    .expect_string()
                    .map(|value| value.to_string())
                    .map_err(Into::<ParseError<'_, ()>>::into)
            })
            .ok()?,
        _ => return None,
    };
    let mut media = Vec::new();
    while let Ok(token) = parser.next() {
        if !matches!(token, Token::Semicolon) {
            media.push(token.clone());
        }
    }
    let applies = match media.as_slice() {
        [] => true,
        [Token::Ident(value)] => {
            value.eq_ignore_ascii_case("all") || value.eq_ignore_ascii_case("screen")
        }
        _ => false,
    };
    Some((target, applies))
}
struct Rules;
impl<'i> AtRuleParser<'i> for Rules {
    type Prelude = ();
    type AtRule = Vec<Rule>;
    type Error = ();
}
impl<'i> QualifiedRuleParser<'i> for Rules {
    type Prelude = Option<Vec<Selector>>;
    type QualifiedRule = Vec<Rule>;
    type Error = ();
    fn parse_prelude<'t>(
        &mut self,
        input: &mut Parser<'i, 't>,
    ) -> Result<Self::Prelude, ParseError<'i, ()>> {
        // A complex selector is rejected only if its rule actually owns writing-mode.
        Ok(input
            .parse_comma_separated(|input| {
                selector(input).ok_or_else(|| input.new_custom_error::<(), ()>(()))
            })
            .ok())
    }
    fn parse_block<'t>(
        &mut self,
        prelude: Self::Prelude,
        _: &ParserState,
        input: &mut Parser<'i, 't>,
    ) -> Result<Vec<Rule>, ParseError<'i, ()>> {
        match declarations(input).map_err(|_| input.new_custom_error(()))? {
            None => Ok(Vec::new()),
            Some((mode, important)) => Ok(prelude
                .ok_or_else(|| input.new_custom_error(()))?
                .into_iter()
                .map(|selector| Rule {
                    selector,
                    mode,
                    important,
                })
                .collect()),
        }
    }
}
impl Styles {
    pub(super) fn read(
        chapter: &Node,
        resource: &str,
        archive: &archive::Archive<'_>,
        cache: &mut StyleCache,
    ) -> Result<Self, Error> {
        let mut styles = Self::default();
        for node in chapter.descendants("*") {
            let rules = match node.name.as_str() {
                "link"
                    if node.attrs.get("rel").is_some_and(|rel| {
                        rel.split_whitespace().any(|value| value == "stylesheet")
                    }) =>
                {
                    let href = node.attr("href")?;
                    match archive::resolve(resource, href) {
                        // A repeated link applies again at its later cascade position.
                        Ok(path) => cache.linked_sheet(&path, archive)?,
                        Err(_) => {
                            cache.skip(href);
                            continue;
                        }
                    }
                }
                "style" => {
                    cache
                        .flatten(
                            resource,
                            &node.text(),
                            archive,
                            &mut vec![resource.to_owned()],
                        )?
                        .0
                }
                _ => continue,
            };
            check(
                styles.rules.len().saturating_add(rules.len()),
                128,
                "writing-mode rules",
            )?;
            styles.rules.extend(rules);
        }
        Ok(styles)
    }
    pub(super) fn mode(
        &self,
        node: &Node,
        inherited: Option<WritingMode>,
    ) -> Result<Option<WritingMode>, Error> {
        let chosen = self
            .rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.selector.matches(node))
            .max_by_key(|(index, rule)| (rule.important, rule.selector.specificity(), *index))
            .map(|(_, rule)| (rule.mode, rule.important));
        let inline = match node.attrs.get("style") {
            Some(text) => {
                let mut input = ParserInput::new(text);
                declarations(&mut Parser::new(&mut input))
                    .map_err(|_| Error::Unsupported("writing-mode declaration"))?
            }
            None => None,
        };
        Ok(match (chosen, inline) {
            (Some((mode, true)), Some((_, false))) => Some(mode),
            (_, Some((mode, _))) | (Some((mode, _)), None) => Some(mode),
            (None, None) => inherited,
        })
    }
}
