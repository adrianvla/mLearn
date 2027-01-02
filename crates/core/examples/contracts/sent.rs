//! Finds words for a person in what the crates send out. They belong in the catalogue: Rust sends a kind, a number or data.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
use syn::{
    Expr, Lit, Member, Pat, Stmt, Token,
    parse::Parser,
    punctuated::Punctuated,
    spanned::Spanned,
    visit::{self, Visit},
};

/// The fields of every contract type that hold text, by the names they have in Rust.
pub type Fields = BTreeMap<String, BTreeSet<String>>;
type Texts<'a> = BTreeMap<String, Vec<&'a Expr>>;

pub fn words_sent(root: &Path, fields: &Fields) -> Vec<String> {
    let mut files = Vec::new();
    for folder in fs::read_dir(root.join("crates")).unwrap() {
        collect(&folder.unwrap().path().join("src"), &mut files);
    }
    collect(&root.join("apps/desktop/src-tauri/src"), &mut files);
    files.sort();
    let parsed: Vec<_> = files
        .iter()
        .map(|path| {
            let source = fs::read_to_string(path).unwrap();
            (path, syn::parse_file(&source).unwrap())
        })
        .collect();
    let mut constants = Constants::default();
    for (_, file) in &parsed {
        constants.visit_file(file);
    }
    let mut found = Vec::new();
    for (path, file) in &parsed {
        let mut search = Search {
            file: path.strip_prefix(root).unwrap().display().to_string(),
            fields,
            constants: &constants.0,
            locals: Texts::new(),
            found: &mut found,
        };
        search.visit_file(file);
    }
    found.sort();
    found.dedup();
    found
}

fn collect(folder: &Path, files: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        if stem == "tests" || stem.ends_with("_tests") {
            continue;
        }
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            files.push(path);
        }
    }
}

fn is_test(attributes: &[syn::Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("test")
            || attribute.path().is_ident("cfg")
                && attribute
                    .parse_args::<syn::Ident>()
                    .is_ok_and(|name| name == "test")
    })
}

/// A letter and a space. An id has no space, and what is filled in is not ours.
fn has_words(text: &str) -> bool {
    let mut depth = 0;
    let own: String = text
        .chars()
        .filter(|letter| {
            depth += i32::from(*letter == '{');
            let is_own = depth == 0;
            depth -= i32::from(*letter == '}');
            is_own
        })
        .collect();
    own.contains(' ') && own.chars().any(char::is_alphabetic)
}

#[derive(Default)]
struct Constants<'a>(Texts<'a>);
impl<'a> Visit<'a> for Constants<'a> {
    fn visit_item_const(&mut self, item: &'a syn::ItemConst) {
        self.0
            .entry(item.ident.to_string())
            .or_default()
            .push(&item.expr);
    }
    fn visit_impl_item_const(&mut self, item: &'a syn::ImplItemConst) {
        self.0
            .entry(item.ident.to_string())
            .or_default()
            .push(&item.expr);
    }
}

struct Search<'a, 'f> {
    file: String,
    fields: &'f Fields,
    constants: &'f Texts<'a>,
    locals: Texts<'a>,
    found: &'f mut Vec<String>,
}

impl<'a> Search<'a, '_> {
    fn check(&mut self, place: &str, value: &Expr) {
        let mut texts = Vec::new();
        self.texts(value, 0, &mut texts);
        for text in texts.into_iter().filter(|text| has_words(text)) {
            let line = value.span().start().line;
            self.found
                .push(format!("{}:{line} {place} {text:?}", self.file));
        }
    }

    /// Every text that the value can be.
    fn texts(&self, value: &Expr, depth: usize, out: &mut Vec<String>) {
        let mut go = |value: &Expr| self.texts(value, depth + 1, out);
        match value {
            _ if depth > 24 => {}
            Expr::Lit(literal) => {
                if let Lit::Str(text) = &literal.lit {
                    out.push(text.value());
                }
            }
            Expr::Macro(call) => {
                let name = call.mac.path.segments.last().unwrap().ident.to_string();
                let arguments = arguments(&call.mac);
                match name.as_str() {
                    "format" => arguments.iter().take(1).for_each(go),
                    "vec" | "concat" => arguments.iter().for_each(go),
                    _ => {}
                }
            }
            Expr::MethodCall(call) => {
                let name = call.method.to_string();
                if matches!(
                    name.as_str(),
                    "into"
                        | "to_string"
                        | "to_owned"
                        | "clone"
                        | "unwrap_or"
                        | "unwrap_or_else"
                        | "or"
                        | "or_else"
                        | "into_boxed_str"
                ) {
                    go(&call.receiver);
                }
                if matches!(
                    name.as_str(),
                    "unwrap_or"
                        | "unwrap_or_else"
                        | "or"
                        | "or_else"
                        | "map"
                        | "map_or"
                        | "map_or_else"
                        | "and_then"
                        | "then"
                        | "then_some"
                ) {
                    call.args.iter().for_each(go);
                }
            }
            Expr::Call(call) => {
                if let Expr::Path(function) = &*call.func {
                    let name = function.path.segments.last().unwrap().ident.to_string();
                    if matches!(
                        name.as_str(),
                        "Some" | "Ok" | "from" | "new" | "Owned" | "Borrowed"
                    ) {
                        call.args.iter().for_each(go);
                    }
                }
            }
            Expr::Path(path) => {
                let name = path.path.segments.last().unwrap().ident.to_string();
                let known = if path.path.segments.len() == 1 {
                    self.locals.get(&name)
                } else {
                    None
                };
                for value in known
                    .or_else(|| self.constants.get(&name))
                    .into_iter()
                    .flatten()
                {
                    go(value);
                }
            }
            Expr::If(choice) => {
                last(&choice.then_branch).into_iter().for_each(&mut go);
                if let Some((_, other)) = &choice.else_branch {
                    go(other);
                }
            }
            Expr::Match(choice) => choice.arms.iter().for_each(|arm| go(&arm.body)),
            Expr::Block(block) => last(&block.block).into_iter().for_each(go),
            Expr::Closure(closure) => go(&closure.body),
            Expr::Paren(inner) => go(&inner.expr),
            Expr::Group(inner) => go(&inner.expr),
            Expr::Reference(inner) => go(&inner.expr),
            Expr::Try(inner) => go(&inner.expr),
            Expr::Array(list) => list.elems.iter().for_each(go),
            _ => {}
        }
    }

    /// The contract type a path names, itself or as the owner of a variant.
    fn contract(&self, path: &syn::Path) -> Option<(String, &BTreeSet<String>)> {
        path.segments.iter().rev().take(2).find_map(|segment| {
            let name = segment.ident.to_string();
            self.fields.get(&name).map(|fields| (name, fields))
        })
    }
}

fn last(block: &syn::Block) -> Option<&Expr> {
    match block.stmts.last() {
        Some(Stmt::Expr(value, None)) => Some(value),
        _ => None,
    }
}

fn arguments(call: &syn::Macro) -> Vec<Expr> {
    Punctuated::<Expr, Token![,]>::parse_terminated
        .parse2(call.tokens.clone())
        .map(|all| all.into_iter().collect())
        .unwrap_or_default()
}

impl<'a> Visit<'a> for Search<'a, '_> {
    fn visit_item_mod(&mut self, item: &'a syn::ItemMod) {
        if !is_test(&item.attrs) {
            visit::visit_item_mod(self, item);
        }
    }
    fn visit_item_fn(&mut self, item: &'a syn::ItemFn) {
        if !is_test(&item.attrs) {
            self.locals = Texts::new();
            visit::visit_item_fn(self, item);
        }
    }
    fn visit_impl_item_fn(&mut self, item: &'a syn::ImplItemFn) {
        if !is_test(&item.attrs) {
            self.locals = Texts::new();
            visit::visit_impl_item_fn(self, item);
        }
    }
    fn visit_local(&mut self, local: &'a syn::Local) {
        let name = match &local.pat {
            Pat::Ident(name) => Some(&name.ident),
            Pat::Type(typed) => match &*typed.pat {
                Pat::Ident(name) => Some(&name.ident),
                _ => None,
            },
            _ => None,
        };
        if let (Some(name), Some(init)) = (name, &local.init) {
            self.locals.insert(name.to_string(), vec![&init.expr]);
        }
        visit::visit_local(self, local);
    }
    fn visit_expr_struct(&mut self, made: &'a syn::ExprStruct) {
        if let Some((name, fields)) = self.contract(&made.path) {
            let fields = fields.clone();
            for field in &made.fields {
                if let Member::Named(member) = &field.member
                    && fields.contains(&member.to_string())
                {
                    self.check(&format!("{name}.{member}"), &field.expr);
                }
            }
        }
        visit::visit_expr_struct(self, made);
    }
    fn visit_expr_assign(&mut self, set: &'a syn::ExprAssign) {
        if let Expr::Field(field) = &*set.left
            && let Member::Named(member) = &field.member
            && self
                .fields
                .values()
                .any(|fields| fields.contains(&member.to_string()))
        {
            self.check(&format!(".{member} ="), &set.right);
        }
        visit::visit_expr_assign(self, set);
    }
    fn visit_macro(&mut self, call: &'a syn::Macro) {
        // What a macro holds belongs to nobody that lives as long as the file, so it is searched on its own.
        let inside = arguments(call);
        let mut search = Search {
            file: self.file.clone(),
            fields: self.fields,
            constants: self.constants,
            locals: self.locals.clone(),
            found: &mut *self.found,
        };
        inside.iter().for_each(|value| search.visit_expr(value));
    }
}
