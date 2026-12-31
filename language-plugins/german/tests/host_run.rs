//! Checks every answer of a run in the real host, as the host's caller does.
//! `MLEARN_GERMAN_RUN=.mlearn/german-output/first-host-run.jsonl cargo test -- --ignored`
use mlearn_core::package::{
    AskPage, AskRequest, CheckResult, Description, LinksPage, LinksRequest, ReadPage, ReadRequest,
};
use serde_json::Value;

fn parse<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap()
}

#[test]
#[ignore = "needs MLEARN_GERMAN_RUN, a run of the built module in the real host"]
fn every_answer_of_the_host_run_passes_its_own_check() {
    let path = std::env::var("MLEARN_GERMAN_RUN").expect("MLEARN_GERMAN_RUN names the run");
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let describe = lines
        .iter()
        .find(|line| line["call"] == "describe")
        .expect("a describe call");
    let language: Description = parse(&describe["ok"]);
    language.check().unwrap();
    let mut checked = 0;
    for line in &lines {
        let Some(answer) = line.get("ok") else {
            assert!(line["error"].is_string(), "an answer or an error: {line}");
            continue;
        };
        let input = &line["input"];
        let result = match line["call"].as_str().unwrap() {
            "describe" => parse::<Description>(answer).check(),
            "links" => {
                let request: LinksRequest = parse(input);
                let in_list = matches!(request, LinksRequest::Page { .. });
                parse::<LinksPage>(answer).check(&language, in_list)
            }
            "read" => parse::<ReadPage>(answer).check(&language, &parse::<ReadRequest>(input)),
            "ask" => parse::<AskPage>(answer).check(&language, &parse::<AskRequest>(input)),
            "check" => {
                let asked: Vec<String> = parse(&line["asked"]);
                parse::<CheckResult>(answer).check(asked.iter().map(String::as_str))
            }
            other => panic!("not a call of the package: {other}"),
        };
        result.unwrap_or_else(|refused| panic!("{refused}: {line}"));
        checked += 1;
    }
    assert!(checked > 0);
    println!("{checked} answers passed their check");
}
