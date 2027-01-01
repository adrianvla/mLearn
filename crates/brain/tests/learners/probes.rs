//! Questions, built only from what a package would say.
use mlearn_brain::{Ask, Inference, Map, Probe};
use mlearn_core::history::{All, Any, LinkEnd, LinkUse, Need, Scaffold, ScaffoldKind, Share};

fn one(link: &LinkEnd) -> Need {
    Need::Link(LinkUse {
        of: link.clone(),
        number: None,
    })
}

fn all(links: &[LinkEnd]) -> Need {
    Need::All(All {
        all: links.iter().map(one).collect(),
    })
}

fn probe(map: &Map, first: &LinkEnd, task: &str, need: Need, minutes: f64) -> Probe {
    let ability = map.links.get(first).expect("the package knows the link");
    Probe {
        task: format!("{task}/{}", ability.kind),
        about: ability.about.clone(),
        ask: Ask {
            need,
            scaffolds: Vec::new(),
            options: 0,
            lures: Vec::new(),
        },
        shows: Vec::new(),
        seen: std::collections::BTreeMap::new(),
        minutes,
    }
}

/// The learner makes the answer, without help.
pub fn typed(map: &Map, link: &LinkEnd) -> Probe {
    probe(map, link, "make", one(link), 0.2)
}

/// One right option and `options - 1` wrong ones, some of them with a link.
pub fn choice(map: &Map, link: &LinkEnd, options: u32, lures: Vec<LinkEnd>) -> Probe {
    let mut probe = probe(map, link, "choose", one(link), 0.13);
    probe.ask.options = options;
    probe.ask.lures = lures;
    probe
}

/// Help on screen gives away `share` of `link`.
pub fn with_help(mut probe: Probe, link: &LinkEnd, share: Share) -> Probe {
    probe.ask.scaffolds.push(Scaffold {
        kind: ScaffoldKind::Package("help".to_owned()),
        gives: [(link.clone(), share)].into(),
    });
    probe
}

/// Needs every one of the links.
pub fn joint(map: &Map, links: &[LinkEnd]) -> Probe {
    probe(map, &links[0], "together", all(links), 0.3)
}

/// The link itself or the way around it.
pub fn either(map: &Map, inference: &Inference) -> Probe {
    let any = vec![one(&inference.to), all(&inference.from)];
    probe(map, &inference.to, "either", Need::Any(Any { any }), 0.25)
}
