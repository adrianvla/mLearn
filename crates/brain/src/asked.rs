//! What was asked, as it was before the answer.
use crate::given::Ask;
use mlearn_core::history::{Answer, LinkEnd, Part, Response, Share};
use std::collections::BTreeMap;

impl Ask {
    /// The question behind one part of a saved answer, without anything the answer tells.
    #[must_use]
    pub fn before(answer: &Answer, part: &Part) -> Self {
        let ms = part.ms.or(answer.ms.as_ref().map(|ms| ms.answered));
        let aids = answer.aid.iter().flatten();
        let shown = aids.filter(|aid| ms.is_none_or(|ms| aid.ms <= i64::from(ms)));
        let mut gives: BTreeMap<LinkEnd, Share> = BTreeMap::new();
        for (link, share) in shown.flat_map(|aid| &aid.gives) {
            let most = gives.entry(link.clone()).or_insert(*share);
            *most = (*most).max(*share);
        }
        let asked: Vec<&LinkEnd> = part.need.uses().iter().map(|link| &link.of).collect();
        let options = match part.resp.as_ref().or(answer.resp.as_ref()) {
            Some(Response::Chose { options, .. }) => options.as_slice(),
            Some(Response::Made(_)) | None => &[],
        };
        let links = options.iter().filter_map(|option| option.link.as_ref());
        Self {
            gives,
            options: u32::try_from(options.len()).unwrap_or(u32::MAX),
            lures: links
                .filter(|link| !asked.contains(link))
                .cloned()
                .collect(),
            need: part.need.clone(),
        }
    }
}
