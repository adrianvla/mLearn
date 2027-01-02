//! Bounded source/linguistic protocol. Offsets are UTF-8 bytes into untouched cue text.
use serde::{Deserialize, Serialize};
macro_rules! model { ($name:ident { $($(#[$attr:meta])* $field:ident : $ty:ty),* $(,)? }) => {
 #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
 #[serde(rename_all="camelCase")]
 #[cfg_attr(feature="typescript", derive(ts_rs::TS))]
 pub struct $name { $($(#[$attr])* pub $field: $ty),* }
}; }
fn normal_rate() -> f64 {
    1.0
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum InspectionTrigger {
    #[default]
    Click,
    Immediate,
    Delayed,
    Modifier,
}
/// What an attached subtitle file carries that the product does not reproduce; only its text and timing are used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum SubtitleLimitation {
    Styling,
    Positioning,
    Effects,
}
/// Audio or subtitles carried inside the media file itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum MediaTrackKind {
    Audio,
    Subtitles,
}
/// Whether an embedded track can be used, and if not, why.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum TrackAvailability {
    Available,
    /// Subtitles stored as pictures; they cannot become text cues.
    ImageSubtitles,
    UnsupportedCodec,
}
// `ordinal` counts tracks of the same kind in file order (the player's track index);
// `number` is the container's track identity used to extract it.
model!(MediaTrack { kind:MediaTrackKind,ordinal:u32,number:u32,language:Option<String>,name:Option<String>,default:bool,availability:TrackAvailability });
/// How slowly and how fast a film can play, alone and in a shared session.
pub const PLAYBACK_RATES: std::ops::RangeInclusive<f64> = 0.5..=2.0;
model!(SourceRecord { id:String,title:String,media_path:String,media_revision:String,subtitle_path:Option<String>,subtitle_revision:Option<String>,package_id:String,package_version:String,position_ms:u32,duration_ms:u32,#[serde(default)] subtitle_offset_ms:i32,#[serde(default)] subtitle_offset_revision:u32,#[serde(default="normal_rate")] playback_rate:f64,#[serde(default)] inspection_trigger:InspectionTrigger,#[serde(default)] subtitle_limitations:Vec<SubtitleLimitation>,#[serde(default)] audio_track:Option<u32> });
model!(Cue {
    index: u32,
    start_ms: u32,
    end_ms: u32,
    text: String
});
model!(SourceWindow { source:SourceRecord,cues:Vec<Cue>,total_cues:u32 });
model!(CuePosition {
    source_id: String,
    subtitle_revision: String,
    cue_index: u32,
    position_ms: u32
});
model!(TranscriptPage { source_id:String,subtitle_revision:String,cues:Vec<Cue>,next_index:Option<u32> });
model!(LevelScale {
    id: String,
    label: String,
    attribution: String
});
model!(InlineLevel {
    scale_id: String,
    level: String,
    label: String,
    rank: u32,
    attribution: String
});
// A package's default word coloring. Each layer names a presentation property
// whose color it contributes: "contour" (the word's pronunciation contour) or
// "label:<id prefix>" (a declared label) or "property:<id prefix>" (a declared
// property). Layer colors blend by weight; Knowledge
// a learner has shown fades the blend toward the neutral text color by
// `known_fade`; `ink` is the share of the blend kept in the final text color.
model!(TextColorLayer {
    property: String,
    weight: f64
});
model!(TextColoring { layers:Vec<TextColorLayer>,known_fade:f64,ink:f64 });
// Packages own linguistic meaning. These bounded display values contain neither
// executable layout nor a core-maintained inventory of language-specific features.
model!(ReadingSpan {
    start: u32,
    end: u32,
    text: String,
    attribution: String,
    #[serde(default,skip_serializing_if="Option::is_none")]
    #[cfg_attr(feature="typescript",ts(optional))]
    base: Option<String>
});
model!(LinguisticLabel { id:String,label:String,color:Option<String>,attribution:String });
model!(ContourUnit {
    text: String,
    height: f64
});
model!(PronunciationContour { id:String,reading:String,units:Vec<ContourUnit>,following_height:Option<f64>,label:String,color:Option<String>,attribution:String });
// `properties` classify a word for coloring (such as part of speech) and are not shown as labels.
model!(LinguisticPresentation { readings:Vec<ReadingSpan>,labels:Vec<LinguisticLabel>,contours:Vec<PronunciationContour>,
    #[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] levels:Option<Vec<InlineLevel>>,
    #[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] properties:Option<Vec<LinguisticLabel>> });
// `text` stays the exact source slice; `display_text` omits authored reading notation.
// One item a token can be, the form and sound that are there, and the link its colour stands for.
// The hints are the package's own. They go back to it and are never kept in the history.
model!(Candidate { item:crate::history::Dot,seen:Vec<crate::history::Dot>,
    #[serde(default,skip_serializing_if="Vec::is_empty")] hints:Vec<String>,link:Option<crate::history::LinkEnd> });
/// What stands at a place of a text. The package decides what is a word.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum TokenContent {
    /// Nothing to look up, such as a comma.
    Text,
    /// The items it can be, the likeliest first.
    Word { candidates: Vec<Candidate> },
    /// A word that the package has no entry for. Nothing is known about it.
    NoEntry,
}
model!(AnalyzedToken { start:u32,end:u32,text:String,content:TokenContent,
    #[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] display_text:Option<String>,
    #[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] presentation:Option<LinguisticPresentation>,#[serde(default,skip_serializing_if="Option::is_none")] #[cfg_attr(feature="typescript",ts(optional))] nearby_meaning:Option<bool>,
    #[serde(default,skip_serializing_if="std::ops::Not::not")] #[cfg_attr(feature="typescript",ts(optional,as="Option<bool>"))] not_studied:bool });
impl AnalyzedToken {
    /// The items it can be. Only a word with an entry has any.
    #[must_use]
    pub fn candidates(&self) -> &[Candidate] {
        match &self.content {
            TokenContent::Word { candidates } => candidates,
            TokenContent::Text | TokenContent::NoEntry => &[],
        }
    }

    pub fn candidates_mut(&mut self) -> &mut [Candidate] {
        match &mut self.content {
            TokenContent::Word { candidates } => candidates,
            TokenContent::Text | TokenContent::NoEntry => &mut [],
        }
    }
}
model!(CueAnalysis { cue:Cue,tokens:Vec<AnalyzedToken> });
model!(AnalysisBatch { source_id:String,subtitle_revision:String,package_id:String,package_version:String,package_revision:String,cues:Vec<CueAnalysis>,annotations:Vec<OccurrenceKnowledge> });
// `dot` is its own name: the links about this meaning end there.
// What says this one meaning stands in `texts`, the best first. A text is never joined with the next one and never cut.
// `language` is the one it is said in. `from` names the dictionary if it only
// fills in because the one the learner chose first says nothing.
model!(Meaning { dot:crate::history::Dot,heading:String,labels:Vec<String>,texts:Vec<String>,examples:Vec<Example>,notes:Vec<String>,language:String,from:Option<String> });
// Where the word stands in the sentence is given in bytes of UTF-8, as [from, to). `means` says what the sentence means,
// `by` who said it.
model!(Example { text:String,word:Vec<(u32,u32)>,means:Option<String>,by:Option<String> });
model!(KnowledgeKey {
    package_id: String,
    item_id: String,
    ability: String
});
// `sound` is for the eye, `reading` for a voice and for a saved word.
model!(ItemSummary { item_id:String,title:String,sound:Option<String>,reading:Option<String>,meaning:Vec<String>,presentation:Option<LinguisticPresentation> });
impl ItemSummary {
    #[must_use]
    pub fn new(item: &crate::package::Item, language: &crate::package::Description) -> Self {
        let title = item.shown.first().map(|shown| shown.v.clone());
        let sounds = item.sounds(language);
        // A row has one line for it.
        let mut room = 512;
        let texts = item.senses.first().map(|sense| sense.texts.iter());
        let texts = texts.into_iter().flatten().map_while(|text| {
            let part: String = text.chars().take(room).collect();
            room -= part.chars().count();
            (!part.is_empty()).then_some(part)
        });
        Self {
            item_id: item.item.to_string(),
            title: title.unwrap_or_default(),
            sound: sounds.shown,
            reading: sounds.reading,
            meaning: texts.collect(),
            presentation: item.presentation.clone(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum DictionaryResult {
    Available {
        summary: ItemSummary,
    },
    Unavailable {
        #[serde(rename = "itemId")]
        item_id: String,
        failure: crate::Failure,
    },
}
model!(DictionaryBatch { source_id:String,subtitle_revision:String,package_id:String,package_version:String,package_revision:String,items:Vec<DictionaryResult> });
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum SubtitleDirection {
    Previous,
    Next,
}
model!(OccurrenceKnowledge {
    cue_index: u32,
    token_start: u32,
    status: String
});
