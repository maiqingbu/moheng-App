//! S2-1: frozen offline replay for the local human-tone proxy.
//!
//! The samples and their Zhuque readings were captured earlier; this test
//! never calls a model or Zhuque's external detector. It only checks that the
//! deterministic proxy ranks every known-failing chapter below the passing
//! synthetic control and that replaying the same sample is stable.

use ai_novel_production_system_core::humanity;
use serde_json::Value;
use std::path::PathBuf;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/humanity_replay")
}

#[test]
fn frozen_replay_separates_known_failures_from_the_passing_control_and_is_stable() {
    let dir = fixture_dir();
    let manifest: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("manifest.json")).expect("manifest"),
    )
    .expect("manifest json");
    assert_eq!(manifest["ruleVersion"], humanity::rule_version());
    let samples = manifest["samples"].as_array().expect("samples");
    assert!(samples.len() >= 9, "frozen replay needs the real samples");

    let mut control_score = None;
    let mut failure_scores = Vec::new();
    for sample in samples {
        let id = sample["id"].as_str().expect("sample id");
        let body = std::fs::read_to_string(dir.join(sample["file"].as_str().unwrap()))
            .unwrap_or_else(|error| panic!("read {id}: {error}"));
        let first = humanity::evaluate(&body);
        let second = humanity::evaluate(&body);
        assert_eq!(first.score, second.score, "{id} replay score is not stable");
        assert_eq!(first.status, second.status, "{id} replay status is not stable");
        assert_eq!(first.findings, second.findings, "{id} replay findings are not stable");
        assert_eq!(
            first.metrics.payload()["oralMarkerPer1k"],
            second.metrics.payload()["oralMarkerPer1k"]
        );
        assert_eq!(sample["expected"], if first.status == "ok" { "pass" } else { "fail" }, "{id}");
        if sample["expected"] == "pass" {
            assert_eq!(first.status, "ok", "{id} findings={:?}", first.findings);
            assert!(first.findings.is_empty(), "{id} findings={:?}", first.findings);
            control_score = Some(first.score);
        } else {
            assert!(
                matches!(first.status, "attention" | "risk"),
                "{id} should not pass: score={} findings={:?}",
                first.score,
                first.findings
            );
            assert!(first.score < 82, "{id} score={}", first.score);
            failure_scores.push((id.to_owned(), first.score));
        }
    }
    let control_score = control_score.expect("passing control");
    for (id, score) in &failure_scores {
        assert!(control_score > *score, "control {control_score} must outrank {id} {score}");
    }
    let payload = humanity::evaluate(
        &std::fs::read_to_string(dir.join("real6-ch1.txt")).unwrap(),
    )
    .payload();
    for key in [
        "narrationSingleSentenceShare",
        "narrationAvgChars",
        "oralMarkerPer1k",
        "writtenParaphraseHits",
    ] {
        assert!(payload["metrics"].get(key).is_some(), "missing metric {key}");
    }
}
