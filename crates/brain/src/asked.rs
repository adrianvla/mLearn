//! What was asked, as it was before the answer.
use crate::given::Ask;
use mlearn_core::history::{Answer, LinkEnd, Part, Response, Scaffold, ScaffoldKind, Share};

impl Ask {
    /// The question behind one part of a saved answer, without anything the answer tells.
    #[must_use]
    pub fn before(answer: &Answer, part: &Part) -> Self {
        let ms = part.ms.or(answer.ms.as_ref().map(|ms| ms.answered));
        let mut scaffolds: Vec<_> = answer.shown(ms).cloned().collect();
        if answer.cut_short {
            // Whoever heard only a part of the question still got a part of it.
            let uses = part.need.uses().into_iter();
            scaffolds.push(Scaffold {
                kind: ScaffoldKind::Cue,
                gives: uses.map(|link| (link.of.clone(), Share::Part)).collect(),
            });
        }
        let asked: Vec<&LinkEnd> = part.need.uses().iter().map(|link| &link.of).collect();
        let options = match part.resp.as_ref().or(answer.resp.as_ref()) {
            Some(Response::Chose { options, .. }) => options.as_slice(),
            Some(Response::Made(_)) | None => &[],
        };
        let links = options.iter().filter_map(|option| option.link.as_ref());
        Self {
            scaffolds,
            options: u32::try_from(options.len()).unwrap_or(u32::MAX),
            lures: links
                .filter(|link| !asked.contains(link))
                .cloned()
                .collect(),
            need: part.need.clone(),
        }
    }
}
