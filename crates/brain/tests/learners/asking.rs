//! What is asked in the past, and in which form.
use super::{land::Land, past::Story, probes};
use mlearn_brain::Probe;
use mlearn_core::history::{LinkEnd, LinkUse, Need, Share};
use std::collections::BTreeSet;

impl Story<'_> {
    pub(super) fn probes(&mut self, now: i64, outside: bool) -> Vec<Probe> {
        let land = self.person.land.clone();
        let map = &land.map;
        let thing = self.thing();
        self.asked[thing] = now;
        let spots = &land.things[thing];
        let weights: Vec<f64> = spots
            .iter()
            .map(|&at| self.person.nature.interest[land.spots[at].kind])
            .collect();
        let at = spots[self.dice.weighted(&weights)];
        let link = &land.spots[at].link;
        if outside {
            // The other program used the name of its day.
            let mut probe = probes::typed(map, link);
            if let Some(old) = land.old.get(&at) {
                probe.ask.need = Need::Link(LinkUse::parse(&old.to_string()).expect("a link"));
            }
            return vec![probe];
        }
        let sibling = spots[self.dice.below(spots.len())];
        let typed = || probes::typed(map, link);
        let mut probe = match self.dice.unit() {
            ..0.38 => typed(),
            ..0.60 => {
                let lures = (0..2 + self.dice.below(2))
                    .map(|_| self.lure(&land, at))
                    .collect::<BTreeSet<_>>();
                probes::choice(map, link, 4, lures.into_iter().collect())
            }
            ..0.70 => probes::with_help(typed(), link, Share::Part),
            ..0.74 => probes::with_help(typed(), link, Share::All),
            ..0.78 => probes::with_help(typed(), &land.spots[sibling].link, Share::All),
            ..0.88 => {
                let other = if land.rules.is_empty() {
                    None
                } else {
                    Some(land.rules[self.dice.below(land.rules.len())])
                };
                let mut links = vec![link.clone()];
                let more = other.filter(|&rule| rule != at);
                links.extend(more.map(|rule| land.spots[rule].link.clone()));
                if other.is_none() {
                    let parts = spots.iter().skip(2).filter(|&&part| part != at);
                    links.extend(parts.map(|&part| land.spots[part].link.clone()));
                }
                let probe = probes::joint(map, &links);
                match links.get(1) {
                    Some(given) if self.dice.chance(0.2) => {
                        probes::with_help(probe, given, Share::All)
                    }
                    _ => probe,
                }
            }
            ..0.93 => self.either(&land, at).unwrap_or_else(typed),
            _ => {
                let each = spots
                    .iter()
                    .map(|&at| probes::typed(map, &land.spots[at].link));
                return each.collect();
            }
        };
        if sibling != at {
            probe.shows.push(land.spots[sibling].link.clone());
        }
        vec![probe]
    }

    fn lure(&mut self, land: &Land, at: usize) -> LinkEnd {
        let listed = land.confusions.get(&at).copied();
        let mixed = self
            .person
            .nature
            .mix_up
            .and_then(|(one, other, _)| match at {
                _ if at == one => Some(other),
                _ if at == other => Some(one),
                _ => None,
            });
        let near = listed.or(mixed).filter(|_| self.dice.chance(0.4));
        let lure = near.unwrap_or_else(|| land.neighbour(at, self.dice.below(12)));
        land.spots[lure].link.clone()
    }

    fn either(&mut self, land: &Land, at: usize) -> Option<Probe> {
        let (kind, from) = land.spots[at].inferences.first()?;
        let inference = mlearn_brain::Inference {
            to: land.spots[at].link.clone(),
            from: from.iter().map(|&at| land.spots[at].link.clone()).collect(),
            kind: kind.clone(),
            helps: None,
        };
        Some(probes::either(&land.map, &inference))
    }
}
