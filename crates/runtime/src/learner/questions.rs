//! What can be asked, as the packages say it, in the words of the brain.
use super::{Pace, SOLUTION_HELPS_MS, shortlist::{MOST, Short}};
use crate::{
    Installed,
    execution::{Cancellation, Failure, declined},
    guest::{LanguageAction, LanguageWork},
    review::Asked,
};
use mlearn_brain::{AbilityFacts, Ask, Confusion, Counts, Goal, Inference, Map, Probe, RULE};
use mlearn_core::{
    ResponseSpec, ReviewAdmission, ReviewSubject, ReviewWorkId,
    history::{Dot, Event, LinkEnd, LinkUse, Need, Scaffold, ScaffoldKind, Share},
    package::{Bridge, Description, LinksRequest},
};
use mlearn_storage::{Candidate, Planned, ProfileStore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::{Arc, OnceLock},
};

/// What is kept about the questions of a package was worked out by this. It is raised when the same
/// answers of a package mean something else here.
const TOLD: u32 = 7;

pub(super) fn made_by() -> String {
    format!("{RULE} questions {TOLD}")
}

pub(super) type Packages = BTreeMap<String, Installed>;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Part {
    pub link: LinkEnd,
    pub kind: String,
}

/// Everything one cue can ask about one thing.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Question {
    /// The name Review has for it.
    pub id: String,
    pub cue: String,
    pub parts: Vec<Part>,
    /// What the cue gives away.
    pub given_away: Vec<LinkEnd>,
    /// How many answers it offers. 0: the learner makes the answer.
    pub options: u32,
    /// The links its options belong to, where they have one.
    pub stand_for: Vec<LinkEnd>,
    /// What the learner has seen once the answer is shown.
    pub shows: Vec<LinkEnd>,
}

/// The neighbours of an item: what can help or confuse, and how each is written.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct Near {
    pub bridges: Vec<Bridge>,
    pub shown: BTreeMap<LinkEnd, String>,
}

/// What a package calls the things the personal numbers are kept for. The brain is told all of
/// them, whatever may be asked now: what it learns must not depend on that.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct Language {
    /// Each kind of link at each end, with its label.
    kinds: Vec<(String, String)>,
    bridges: Vec<(String, String)>,
}

/// What a package says about a candidate. No questions: nothing to ask, or nothing to study.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct Told {
    pub questions: Vec<Question>,
    /// How often its item comes up, as a share of everything met. Missing: not known.
    pub share: Option<f64>,
}

/// One candidate with its questions.
pub(super) struct Subject {
    pub candidate: Candidate,
    pub stamp: String,
    pub told: Told,
    pub near: OnceLock<Near>,
}

/// A goal with its links under their first names.
#[derive(Clone)]
pub(super) struct Wish {
    name: String,
    links: HashSet<LinkEnd>,
    counts: Counts,
}

/// How something came in front of the learner. The later one says more about it.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum How {
    /// In a text, in the Inspector, or by a solution that was only looked at.
    Beside,
    /// By the cue of a question that is still open.
    OpenCue,
    /// By the solution of a question that was answered.
    Answered,
}

/// When and how something was last in front of the learner, as far as that still matters now.
#[derive(Default)]
pub(super) struct Seen {
    all: BTreeMap<LinkEnd, (i64, How)>,
    now: i64,
}

impl Seen {
    pub fn new(now: i64) -> Self {
        Self { all: BTreeMap::new(), now }
    }

    /// A look at the word after its solution does not make it a word that was only looked up.
    pub fn add(&mut self, link: &LinkEnd, at: i64, how: How) {
        let (last, most) = self.all.entry(link.clone()).or_insert((at, how));
        (*last, *most) = (at.max(*last), how.max(*most));
    }

    fn of(&self, link: &LinkEnd) -> Option<(i64, How)> {
        self.all.get(link).copied()
    }
}

/// Everything that may be asked, and why it is wanted.
#[derive(Clone, Default)]
pub(super) struct Askable {
    pub mark: i64,
    /// When the first of its plans passes. Afterwards it wants the wrong things.
    pub until: Option<i64>,
    pub subjects: Vec<Arc<Subject>>,
    /// How many of the first of these may be asked whatever the plans want: the learner's cards,
    /// and what they answered or do not know.
    pub own: usize,
    /// Every question, by its subject and its place there.
    pub all: Arc<Vec<(Arc<Subject>, usize)>>,
    pub wishes: Vec<Wish>,
    /// The first name of every link that has several.
    pub first: HashMap<LinkEnd, LinkEnd>,
    pub languages: BTreeMap<String, Arc<Language>>,
    /// The releases it was read with.
    pub releases: BTreeMap<String, String>,
    /// Which of `all` can win now.
    pub short: Short,
    /// Not every package has said what it can ask yet.
    pub is_partial: bool,
    /// The packages have said what is near everything here.
    pub is_near: bool,
    /// A package that is not installed, if something waits for it.
    pub missing: Option<String>,
}

pub(super) fn key(candidate: &Candidate) -> String {
    match candidate {
        Candidate::Material { material_id, .. } => format!("material {}", material_id.0),
        Candidate::Item {
            package_id,
            item_id,
        } => format!("item {package_id} {item_id}"),
    }
}

pub(super) fn package_of(candidate: &Candidate) -> &str {
    match candidate {
        Candidate::Material { package_id, .. } | Candidate::Item { package_id, .. } => package_id,
    }
}

pub(super) fn item_of(candidate: &Candidate) -> Option<&str> {
    match candidate {
        Candidate::Material { item_id, .. } => item_id.as_deref(),
        Candidate::Item { item_id, .. } => Some(item_id),
    }
}

/// The personal numbers of the brain are kept for each of these, so for each language apart.
pub(super) fn kind(package: &str, link: &str, end: &str) -> String {
    format!("{package} {link}>{end}")
}

/// A link that is never asked and stands for all others of its kind.
pub(super) fn usual(kind: &str) -> Option<LinkEnd> {
    LinkEnd::parse(kind).ok()
}

fn bridge_kind(package: &str, bridge: &str) -> String {
    format!("{package} {bridge}")
}

pub(super) fn language(package: &str, description: &Description) -> Language {
    let kinds = description.kinds.iter().flat_map(|link| {
        link.ends.iter().map(|end| {
            let mut abilities = description.abilities.iter();
            let ability = abilities.find(|one| one.kind == link.id && one.end == end.end);
            let label = ability.map_or(&link.label, |ability| &ability.label);
            (kind(package, &link.id, end.end.as_str()), label.clone())
        })
    });
    let bridges = description.bridges.iter();
    Language {
        kinds: kinds.collect(),
        bridges: bridges
            .map(|bridge| (bridge_kind(package, &bridge.id), bridge.label.clone()))
            .collect(),
    }
}

pub(super) fn work(package: &Installed) -> LanguageWork {
    LanguageWork {
        package: package.clone(),
        cancellation: Cancellation::durable(),
        action: LanguageAction::Describe,
    }
}

/// The questions of a candidate as its package makes them now.
pub(super) fn asked(
    store: &ProfileStore,
    package: &Installed,
    candidate: &Candidate,
) -> Result<Vec<Asked>, Failure> {
    match candidate {
        Candidate::Material { material_id, .. } => {
            let material = store.material(material_id).map_err(declined)?;
            work(package).material_questions(&material)
        }
        Candidate::Item { item_id, .. } => work(package).item_questions(item_id, None, None),
    }
}

pub(super) fn question(package: &str, asked: &Asked) -> Question {
    let kinds: HashMap<_, _> = asked
        .meant
        .iter()
        .filter_map(|event| match event {
            Event::Def(def) => Some((&def.link, def.kind.as_str())),
            _ => None,
        })
        .collect();
    let parts = asked.question.parts.iter().map(|part| Part {
        link: part.link.clone(),
        kind: kind(
            package,
            kinds.get(&part.link.link).copied().unwrap_or_default(),
            part.link.end.as_str(),
        ),
    });
    Question {
        id: asked.question.id.clone(),
        cue: asked.question.cue.clone(),
        parts: parts.collect(),
        given_away: asked.question.given_away.clone(),
        options: match &asked.task.response_spec {
            ResponseSpec::ChoiceId { options } => u32::try_from(options.len()).unwrap_or(u32::MAX),
            ResponseSpec::SelfReport | ResponseSpec::TypedText { .. } => 0,
        },
        stand_for: asked.task.stands_for.values().cloned().collect(),
        shows: asked.task.solution_gives_away.clone(),
    }
}

pub(super) fn near(package: &Installed, item: &str) -> Result<Near, Failure> {
    let work = work(package);
    let request = LinksRequest::Around {
        item: Dot::parse(item).map_err(|error| Failure::Operation(error.to_string()))?,
        after: None,
    };
    let page = work.links(&*work.language()?, &request)?;
    let mut shown = BTreeMap::new();
    let wanted: BTreeSet<_> = page.bridges.iter().map(|bridge| &bridge.to).collect();
    // What is nothing to study is no guess either.
    let studied = page.items.iter().filter(|item| !item.not_studied);
    for link in studied.flat_map(|item| &item.links) {
        for end in link.ends.keys() {
            let this = LinkEnd {
                link: link.link.clone(),
                end: end.clone(),
            };
            let cue = link.ends.iter().find(|(other, _)| *other != end);
            if wanted.contains(&this)
                && let Some(text) = cue.and_then(|(_, meaning)| meaning.shown.first())
            {
                shown.insert(this, text.v.clone());
            }
        }
    }
    Ok(Near {
        bridges: page.bridges,
        shown,
    })
}

pub(super) fn releases(packages: &Packages) -> Result<BTreeMap<String, String>, Failure> {
    let each = packages.iter();
    each.map(|(id, package)| Ok((id.clone(), package.revision()?)))
        .collect()
}

impl Askable {
    /// Adds what follows from the subjects and the plans. Until everything is compared again, what
    /// could win before can win, and what is new. An import brings thousands at once, and nobody
    /// chooses among so many: then the new ones wait among the spare ones.
    pub fn complete(mut self, planned: &[Planned], before: &Self) -> Self {
        let each = self.subjects.iter().flat_map(|subject| {
            let places = 0..subject.told.questions.len();
            places.map(|at| (subject.clone(), at))
        });
        self.all = Arc::new(each.collect());
        self.wishes = self.wishes(planned);
        let place = |(subject, at): &(Arc<Subject>, usize)| (Arc::as_ptr(subject), *at);
        let known: HashSet<_> = before.all.iter().map(place).collect();
        let is_new = |one: &(_, usize)| !known.contains(one);
        let has_few = self.all.iter().map(place).filter(is_new).count() <= MOST;
        let still = |before_them: &[usize], takes_new: bool| {
            let could = before_them.iter().map(|&at| place(&before.all[at]));
            let could: HashSet<_> = could.collect();
            let each = self.all.iter().map(place).enumerate();
            let each = each.filter(|(_, one)| could.contains(one) || takes_new && is_new(one));
            each.map(|(at, _)| at).collect()
        };
        self.short = Short {
            first: still(&before.short.first, has_few),
            spare: still(&before.short.spare, true),
        };
        self
    }

    /// With any goal the brain wants only what goals name. What may be asked without a plan stays
    /// wanted, so it is a goal without a day beside the plans. Anything new comes from the plans.
    fn wishes(&self, planned: &[Planned]) -> Vec<Wish> {
        if planned.is_empty() {
            return Vec::new();
        }
        let first = |link: &LinkEnd| self.first(link).clone();
        let plans = planned.iter().map(|plan| Wish {
            name: plan.outcome_id.clone(),
            links: plan.links.iter().map(first).collect(),
            counts: plan.by.map_or(Counts::Lasting, Counts::At),
        });
        let own = self.subjects[..self.own].iter();
        let questions = own.flat_map(|subject| &subject.told.questions);
        let parts = questions.flat_map(|question| &question.parts);
        let own = Wish {
            name: "own".into(),
            links: parts.map(|part| first(&part.link)).collect(),
            counts: Counts::Lasting,
        };
        plans.chain([own]).collect()
    }

    /// Leaves out something its package makes another question of by now.
    pub fn without(&self, subject: &Arc<Subject>) -> Self {
        let is_other = |one: &Arc<Subject>| !Arc::ptr_eq(one, subject);
        let kept: Vec<usize> = (0..self.all.len())
            .filter(|&at| is_other(&self.all[at].0))
            .collect();
        let left = |short: &[usize]| {
            let left = short.iter();
            left.filter_map(|at| kept.binary_search(at).ok()).collect()
        };
        Self {
            short: Short {
                first: left(&self.short.first),
                spare: left(&self.short.spare),
            },
            all: Arc::new(kept.iter().map(|&at| self.all[at].clone()).collect()),
            ..self.clone()
        }
    }

    pub fn with_short(&self, short: Short) -> Self {
        Self {
            short,
            ..self.clone()
        }
    }

    pub fn is_about(&self, packages: &Packages) -> Result<bool, Failure> {
        Ok(self.releases == releases(packages)?)
    }

    /// Whether every plan it was made for is still to come.
    pub fn is_open(&self, now: i64) -> bool {
        self.until.is_none_or(|until| until > now)
    }

    fn first<'a>(&'a self, link: &'a LinkEnd) -> &'a LinkEnd {
        self.first.get(link).unwrap_or(link)
    }

    /// The goals as far as these probes are concerned. The brain looks up nothing else, and
    /// reading every link of a long plan again for each block would take longer than choosing.
    /// Plans whose day has passed want nothing any more.
    pub fn goals_of(&self, probes: &[Probe], now: i64) -> Vec<Goal> {
        let open = self
            .wishes
            .iter()
            .filter(|wish| wish.counts.is_open(now));
        open.map(|wish| {
            let asked = probes.iter().flat_map(|probe| probe.ask.need.uses());
            let wanted = asked.filter(|link| wish.links.contains(self.first(&link.of)));
            Goal {
                name: wish.name.clone(),
                links: wanted.map(|link| link.of.clone()).collect(),
                weight: 1.0,
                counts: wish.counts,
            }
        })
        .collect()
    }

    pub fn has_any(&self, language: Option<&str>) -> bool {
        (0..self.all.len()).any(|at| self.is_of(at, language))
    }

    pub fn by_language(&self, questions: Vec<usize>) -> impl Iterator<Item = Vec<usize>> {
        let mut each: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for at in questions {
            let language = package_of(&self.all[at].0.candidate);
            each.entry(language).or_default().push(at);
        }
        each.into_values()
    }

    /// Whether a question is about this language. No language: about any.
    pub fn is_of(&self, at: usize, language: Option<&str>) -> bool {
        language.is_none_or(|language| package_of(&self.all[at].0.candidate) == language)
    }

    pub fn question(&self, at: usize) -> &Question {
        let (subject, place) = &self.all[at];
        &subject.told.questions[*place]
    }

    /// The probes of some questions, each with the question it is a part of.
    pub fn probes(
        &self,
        questions: impl IntoIterator<Item = usize>,
        seen: &Seen,
        pace: &Pace,
    ) -> (Vec<Probe>, Vec<(usize, usize)>) {
        let (mut probes, mut places) = (Vec::new(), Vec::new());
        for at in questions {
            let question = self.question(at);
            let given = question.given_away.iter();
            let mut scaffolds = vec![Scaffold {
                kind: ScaffoldKind::Cue,
                gives: given.map(|link| (link.clone(), Share::All)).collect(),
            }];
            let parts = || question.parts.iter().map(|part| &part.link);
            let just = |link: &LinkEnd| seen.of(link).filter(|(at, _)| seen.now - at < SOLUTION_HELPS_MS);
            // Its cue and its answer were on the screen with that part, so no other part is fresh.
            let answered = parts().filter_map(|link| just(link).filter(|(_, how)| *how == How::Answered));
            let answered = answered.map(|(at, _)| at).max();
            let before = parts().filter(|link| answered.is_some() || just(link).is_some());
            let before: BTreeMap<_, _> = before.map(|link| (link.clone(), Share::All)).collect();
            let solutions = parts().filter_map(|link| {
                let own = seen.of(link).filter(|(_, how)| *how != How::Beside);
                let at = own.map(|(at, _)| at).max(answered)?;
                Some((link.clone(), at))
            });
            let solutions: BTreeMap<_, _> = solutions.collect();
            if !before.is_empty() {
                let kind = match solutions.is_empty() {
                    true => ScaffoldKind::Inspector,
                    false => ScaffoldKind::SolutionBefore,
                };
                scaffolds.push(Scaffold {
                    kind,
                    gives: before,
                });
            }
            // One cue is one encounter: two of them could each give the answer to both.
            let Ok(about) = Dot::parse(&question.id) else {
                continue;
            };
            for (place, part) in question.parts.iter().enumerate() {
                let lures = question.stand_for.iter();
                probes.push(Probe {
                    task: part.link.to_string(),
                    about: about.clone(),
                    ask: Ask {
                        need: Need::Link(LinkUse {
                            of: part.link.clone(),
                            number: None,
                        }),
                        scaffolds: scaffolds.clone(),
                        options: question.options,
                        lures: lures.filter(|link| **link != part.link).cloned().collect(),
                    },
                    shows: question.shows.clone(),
                    seen: solutions.clone(),
                    minutes: pace.minutes(&part.link),
                });
                places.push((at, place));
            }
        }
        (probes, places)
    }

    /// The part of the language that this learner has to do with. What the brain believes and
    /// learns follows from the packages and from `answered` alone. The candidates add links
    /// nobody has answered, which say nothing about any other.
    pub fn map(
        &self,
        answered: BTreeMap<LinkEnd, String>,
        renamed: Vec<(LinkEnd, LinkEnd)>,
    ) -> Map {
        let mut map = Map {
            renamed,
            ..Map::default()
        };
        for language in self.languages.values() {
            for (kind, _) in &language.kinds {
                if let Some(link) = usual(kind)
                    && let Ok(about) = Dot::parse(link.link.as_str())
                {
                    map.links.insert(link, ability(kind.clone(), about, None));
                }
            }
            for (kind, _) in &language.bridges {
                if let Some(link) = usual(&format!("{kind}>way")) {
                    map.inferences.push(Inference {
                        to: link.clone(),
                        from: vec![link],
                        kind: kind.clone(),
                        helps: None,
                    });
                }
            }
        }
        for (link, kind) in answered {
            if let Ok(about) = Dot::parse(link.link.as_str()) {
                let link = self.first(&link).clone();
                map.links.insert(link, ability(kind, about, None));
            }
        }
        for subject in &self.subjects {
            let about = match item_of(&subject.candidate) {
                Some(item) => Dot::parse(item),
                None => Dot::parse(&key(&subject.candidate)),
            };
            let Ok(about) = about else { continue };
            let questions = subject.told.questions.iter();
            for part in questions.flat_map(|question| &question.parts) {
                let link = self.first(&part.link).clone();
                // What was answered stays the kind it was answered as.
                let known = map.links.get(&link).map(|known| known.kind.clone());
                let kind = known.unwrap_or_else(|| part.kind.clone());
                let ability = ability(kind, about.clone(), subject.told.share);
                map.links.insert(link, ability);
            }
        }
        // The order decides which number an inference gets, so it must not depend on this device.
        let mut bridges = BTreeMap::new();
        for subject in &self.subjects {
            let package = package_of(&subject.candidate);
            for bridge in subject
                .near
                .get()
                .into_iter()
                .flat_map(|near| &near.bridges)
            {
                let (to, from) = (self.first(&bridge.to), self.first(&bridge.from));
                if map.links.contains_key(to) && map.links.contains_key(from) {
                    bridges.insert((to, from, bridge_kind(package, &bridge.kind)), bridge);
                }
            }
        }
        for ((to, from, kind), bridge) in bridges {
            map.inferences.push(Inference {
                to: to.clone(),
                from: vec![from.clone()],
                kind: kind.clone(),
                helps: bridge.helps,
            });
            map.confusions.push(Confusion {
                one: from.clone(),
                other: to.clone(),
                kind,
                confuses: bridge.confuses,
            });
        }
        map
    }

    /// How a link is written, and what kind it is.
    pub fn written(&self) -> HashMap<&LinkEnd, (&str, &str)> {
        let mut found = HashMap::new();
        for question in self.subjects.iter().flat_map(|one| &one.told.questions) {
            for part in &question.parts {
                found.insert(&part.link, (question.cue.as_str(), part.kind.as_str()));
            }
        }
        found
    }

    /// What the package says is easily taken for a link, the likeliest first, with how it is written.
    pub fn easily_mixed_up(&self, link: &LinkEnd) -> Vec<(LinkEnd, String)> {
        let mut found: Vec<(f64, &LinkEnd, &String)> = Vec::new();
        for near in self.subjects.iter().filter_map(|one| one.near.get()) {
            let bridges = near.bridges.iter().filter(|bridge| bridge.from == *link);
            found.extend(bridges.filter_map(|bridge| {
                let likely = bridge.confuses.filter(|likely| *likely > 0.0)?;
                Some((likely, &bridge.to, near.shown.get(&bridge.to)?))
            }));
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        let each = found.into_iter();
        each.map(|(_, link, shown)| (link.clone(), shown.clone()))
            .collect()
    }

    /// The package behind a personal number, and what it calls it.
    pub fn labels(&self) -> HashMap<&str, (&str, &str)> {
        let each = self.languages.iter().flat_map(|(package, language)| {
            let all = language.kinds.iter().chain(&language.bridges);
            all.map(move |(kind, label)| (kind.as_str(), (package.as_str(), label.as_str())))
        });
        each.collect()
    }
}

fn ability(kind: String, about: Dot, frequency: Option<f64>) -> AbilityFacts {
    AbilityFacts {
        kind,
        about,
        rank: None,
        frequency,
    }
}

/// The question itself, made again by its package. Nothing: it is another one by now.
pub(super) fn admission(
    store: &ProfileStore,
    packages: &Packages,
    subject: &Subject,
    question: &Question,
    links: &[LinkEnd],
) -> Result<Option<ReviewAdmission>, Failure> {
    let id = package_of(&subject.candidate);
    if let Some(item) = item_of(&subject.candidate)
        && store.is_excluded(id, item).map_err(declined)?
    {
        return Ok(None);
    }
    let package = packages
        .get(id)
        .ok_or_else(|| Failure::Operation("Review language package became unavailable".into()))?;
    let found = asked(store, package, &subject.candidate)?;
    let mut found = found.into_iter();
    let Some(Asked {
        question: mut whole,
        task,
        meant,
    }) = found.find(|asked| asked.question.id == question.id)
    else {
        return Ok(None);
    };
    whole.parts.retain(|part| links.contains(&part.link));
    if whole.parts.len() != links.len() {
        return Ok(None);
    }
    let (review_subject, source) = match &subject.candidate {
        Candidate::Material {
            material_id,
            revision,
            ..
        } => {
            let material = store.material(material_id).map_err(declined)?;
            if material.revision != *revision || material.excluded {
                return Ok(None);
            }
            let subject = ReviewSubject::Material {
                material_id: material_id.clone(),
                material_revision: *revision,
            };
            (subject, material.content.source)
        }
        Candidate::Item { item_id, .. } => {
            let subject = ReviewSubject::Item {
                item_id: item_id.clone(),
            };
            (subject, None)
        }
    };
    let revision = package.revision()?;
    let identity = serde_json::to_vec(&("chosen", &review_subject, id, &revision, &whole))
        .map_err(|error| Failure::Operation(error.to_string()))?;
    Ok(Some(ReviewAdmission {
        work_id: ReviewWorkId(format!("{:x}", Sha256::digest(identity))),
        subject: review_subject,
        package_id: id.to_owned(),
        package_version: package.manifest.version.clone(),
        package_revision: revision,
        item: item_of(&subject.candidate).map(str::to_owned),
        question: whole,
        source,
        // It says what showing the answer gives away, such as the other direction of a card.
        task: Some(task),
        meant,
    }))
}
