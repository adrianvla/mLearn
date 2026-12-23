use crate::{
    Runtime, native_test_profile::NativeTestProfile, watch::source_execution_tests::package_runtime,
};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    sync::atomic::{AtomicU64, Ordering},
};

const PACKAGE: &str = "org.mlearn.japanese";
const SENTENCES: [&str; 3] = [
    "昨日の夕方に駅前の小さな本屋で見つけた古い旅行記を読みながら祖母が淹れてくれた温かいお茶をゆっくり飲んでいました。",
    "長い冬が終わって山の雪が溶け始めると村の人たちは畑へ出かけて新しい種を蒔く準備を急がなければなりませんでした。",
    "電車が遅れていたせいで約束の時間に間に合わなかった友人は息を切らして走ってくると申し訳なさそうに頭を下げて謝りました。",
];

thread_local! {
    static CALLS: Cell<usize> = const { Cell::new(0) };
    static CANCEL_AT: Cell<Option<usize>> = const { Cell::new(None) };
}
/// Counts the real analyzer calls of this thread and can cancel the source during one of them.
pub(crate) fn on_guest_call(capability: &str, epoch: &AtomicU64) {
    if capability != "text.analyze.v1" {
        return;
    }
    let call = CALLS.get() + 1;
    CALLS.set(call);
    if CANCEL_AT.get() == Some(call) {
        epoch.fetch_add(1, Ordering::Relaxed);
    }
}

struct Reader {
    _directory: NativeTestProfile,
    runtime: Runtime,
    source: Value,
    text: String,
}
struct Passage {
    analysis: Value,
    calls: usize,
    last_character: usize,
}
impl Reader {
    fn open(paragraphs: &[String]) -> Self {
        let directory = NativeTestProfile::new();
        let (mut runtime, _) = package_runtime(&directory.path().join("profile"), PACKAGE);
        let path = directory.path().join("reader.txt");
        std::fs::write(&path, paragraphs.join("\n\n")).unwrap();
        let opened = execute(
            &mut runtime,
            json!({"type":"open_document","path":path,"packageId":PACKAGE}),
        );
        assert_eq!(opened["type"], "document", "{opened}");
        Self {
            _directory: directory,
            runtime,
            source: opened["window"]["source"].clone(),
            text: paragraphs[0].clone(),
        }
    }
    /// The reply for one position and the analyzer calls it cost.
    fn read(&mut self, block: usize, offset: usize) -> (Value, usize) {
        CALLS.set(0);
        let reply = execute(
            &mut self.runtime,
            json!({"type":"analyze_document","sourceId":self.source["id"],"position":{
                "parserRevision":self.source["parserRevision"],"resource":"text",
                "blockId":format!("byte:{block}"),"offset":offset,
            }}),
        );
        (reply, CALLS.get())
    }
    fn last_character(&self) -> usize {
        self.text.char_indices().next_back().unwrap().0
    }
    /// Each passage of the first paragraph, read in order: what one passage returns and costs.
    fn sequential(&mut self) -> Vec<Passage> {
        let mut passages = Vec::new();
        let mut offset = 0;
        while offset < self.text.len() {
            let (analysis, calls) = self.read(0, offset);
            let block = &analysis["batch"]["blocks"][0];
            assert_eq!(block["start"], offset, "{analysis}");
            offset += block["text"].as_str().unwrap().len();
            let last_character = self.text[..offset].char_indices().next_back().unwrap().0;
            passages.push(Passage {
                analysis,
                calls,
                last_character,
            });
        }
        passages
    }
    fn select_language(&mut self) {
        let selected = execute(
            &mut self.runtime,
            json!({"type":"set_document_language","sourceId":self.source["id"],"packageId":PACKAGE}),
        );
        assert_eq!(selected["type"], "document", "{selected}");
    }
}
fn execute(runtime: &mut Runtime, request: Value) -> Value {
    serde_json::from_str(&runtime.execute(&request.to_string())).unwrap()
}
fn paragraph(bytes: usize) -> String {
    let mut text = String::new();
    for sentence in SENTENCES.iter().cycle() {
        if text.len() >= bytes {
            break;
        }
        text.push_str(sentence);
    }
    text
}
fn calls(passages: &[Passage]) -> usize {
    passages.iter().map(|passage| passage.calls).sum()
}

#[test]
fn after_one_jump_any_position_of_the_block_costs_one_passage() {
    // Given: a 10 KB paragraph read in order by one runtime and jumped to its end by another.
    let text = [paragraph(10 * 1024)];
    let expected = Reader::open(&text).sequential();
    let (last, earlier) = expected.split_last().unwrap();
    let mut reader = Reader::open(&text);
    let (reply, cost) = reader.read(0, last.last_character);
    assert_eq!(reply, last.analysis);
    assert_eq!(
        cost,
        calls(&expected),
        "the first jump walks the block once"
    );
    assert!(
        earlier.len() > 16,
        "far more passages than the token cache holds"
    );

    // When/Then: paging back, then returning to the end, never repeats the walk.
    for passage in earlier.iter().rev().chain([last]) {
        let (reply, cost) = reader.read(0, passage.last_character);
        assert_eq!(reply, passage.analysis);
        assert_eq!(cost, passage.calls, "at byte {}", passage.last_character);
    }
}

#[test]
fn a_cancelled_walk_keeps_the_edges_it_verified() {
    // Given: a jump cancelled during the first analyzer call after four whole passages.
    let text = [paragraph(2048)];
    let expected = Reader::open(&text).sequential();
    let (verified, rest) = expected.split_at(4);
    let mut reader = Reader::open(&text);
    CANCEL_AT.set(Some(calls(verified) + 1));
    let (reply, _) = reader.read(0, reader.last_character());
    CANCEL_AT.set(None);
    assert_eq!(reply["code"], "cancelled", "{reply}");

    // When: the same jump is made again.
    let (reply, cost) = reader.read(0, reader.last_character());

    // Then: it continues where the cancelled one stopped.
    assert_eq!(reply, expected.last().unwrap().analysis);
    assert_eq!(cost, calls(rest));
}

#[test]
fn a_changed_package_never_starts_from_the_edges_of_another() {
    // Given: a block whose edges are known for the installed package.
    let text = [paragraph(1024)];
    let whole = calls(&Reader::open(&text).sequential());
    let mut reader = Reader::open(&text);
    let end = reader.last_character();
    assert_eq!(reader.read(0, end).1, whole);
    let original = reader.runtime.installed[PACKAGE].manifest.clone();

    // When/Then: a replacement that kept its version walks the block itself.
    let installed = reader.runtime.installed.get_mut(PACKAGE).unwrap();
    installed.manifest.display_name = Some("Rebuilt".into());
    assert_eq!(reader.read(0, end).1, whole);

    // And so does a new version, and the first one once it is selected again.
    let installed = reader.runtime.installed.get_mut(PACKAGE).unwrap();
    installed.manifest.version.push_str("-next");
    reader.select_language();
    assert_eq!(reader.read(0, end).1, whole);
    reader.runtime.installed.get_mut(PACKAGE).unwrap().manifest = original;
    reader.select_language();
    assert_eq!(reader.read(0, end).1, whole);
}

#[test]
fn edges_are_kept_for_recent_blocks_and_the_oldest_block_is_forgotten_first() {
    // Given: more paragraphs than are remembered, each jumped to its end once.
    let text = vec![paragraph(512); 40];
    let expected = Reader::open(&text).sequential();
    let mut reader = Reader::open(&text);
    let end = reader.last_character();
    let block = |index: usize| index * (text[0].len() + 2);
    for index in 0..text.len() {
        assert_eq!(reader.read(block(index), end).1, calls(&expected));
    }

    // When/Then: a recent paragraph still costs one passage; the oldest is walked again.
    assert_eq!(
        reader.read(block(30), end).1,
        expected.last().unwrap().calls
    );
    assert_eq!(reader.read(block(0), end).1, calls(&expected));
}
