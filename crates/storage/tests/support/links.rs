//! The links of invented list entries, and what a learner says about them.
use mlearn_core::{
    Environment,
    history::{Event, EventId, LinkEnd, Said, Say},
};
use mlearn_storage::{Clock, ProfileStore};

/// The link that stands for an ability of an entry.
pub fn link(entry: &str, ability: &str) -> LinkEnd {
    let ability = ability.rsplit(':').next().unwrap();
    LinkEnd::parse(&format!("x:{entry}/{ability}>end")).unwrap()
}

/// `None` takes back what was said before.
pub fn say(store: &mut ProfileStore, command: &str, link: LinkEnd, known: Option<bool>) {
    let said = match known {
        Some(true) => Said::Known(link),
        Some(false) => Said::Unknown(link),
        None => Said::Withdraw(link),
    };
    let make = |stamp| {
        Event::Say(Say {
            stamp,
            environment: Environment::Reader.into(),
            rel: [("x".to_owned(), "1".to_owned())].into(),
            cue: vec![],
            scaffolds: vec![],
            said,
        })
    };
    let at = Clock {
        t: 1_700_000_000_000,
        z: 0,
    };
    let id = EventId::of("command", &[command]);
    assert!(store.record_event(&id, at, &[], make).unwrap());
}
