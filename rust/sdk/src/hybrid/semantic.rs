//! Optional ranking hints for English sentence reviews. This module never
//! changes a quote, moves a hit, or supplies evidence for strict answers.
mod features;
mod weights;

use local_intelligence::Error;
use serde_json::{json, Value};

fn score(hit: &Value) -> Option<features::Score> {
    Some(features::Score {
        passage: hit.get("rerankScore")?.as_f64()?,
        sentence: hit.get("review")?.get("score")?.as_f64()?,
        similarity: hit.get("similarity")?.as_f64()?,
    })
}

pub(super) fn annotate(
    question: &str,
    items: &mut [Value],
    mut rescore: impl FnMut(&str, &str) -> Result<f32, Error>,
) -> Result<(), Error> {
    let Some((top, rest)) = items.split_first_mut() else {
        return Ok(());
    };
    let Some(quote) = top["review"]["quote"].as_str() else {
        return Ok(());
    };
    let Some(best) = score(top) else {
        return Ok(());
    };
    let Some(alternatives) = rest.iter().take(2).map(score).collect::<Option<Vec<_>>>() else {
        return Ok(());
    };
    let contrasts = features::probes(question, quote)
        .into_iter()
        .map(|shorter| rescore(&shorter, quote).map(f64::from))
        .collect::<Result<Vec<_>, _>>()?;
    let Some((row, allowed)) = features::extract(question, quote, best, &alternatives, &contrasts)
    else {
        return Ok(());
    };
    let logit = row
        .iter()
        .zip(weights::WEIGHTS)
        .fold(weights::BIAS, |logit, (x, w)| logit + x * w);
    let support = 1. / (1. + (-logit).exp());
    top["review"]["supportScore"] = json!(support);
    top["review"]["recommended"] = json!(allowed && support >= weights::CUTOFF);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(quote: &str, logit: f64, similarity: f64) -> Value {
        json!({"text":quote, "similarity":similarity,"rerankScore":logit,
               "review":{"quote":quote,"score":logit}})
    }

    #[test]
    fn contrast_is_bounded_and_keeps_original_unicode() {
        let probes = features::probes("Where are İpek’s books?", "Her books are on the desk.");
        assert_eq!(probes[0], "Where are ’s books?");
        let long = "What does red blue green orange purple gold yellow brown black mean?";
        assert_eq!(
            features::probes(long, "The desk.").len(),
            features::MAX_PROBES
        );
        assert!(features::probes(&"a".repeat(2049), "The desk.").is_empty());
    }

    #[test]
    fn scope_clash_suppresses_even_a_high_score_and_keeps_other_hits_intact() {
        let passage = "The workshop opens at eight on Monday.";
        let other = hit("The wall is green.", -10., 0.1);
        let mut hits = vec![hit(passage, 11., 0.95), other.clone()];
        annotate("When does the workshop close?", &mut hits, |_, _| Ok(-5.)).unwrap();
        assert_eq!(hits[0]["review"]["recommended"], false);
        assert_eq!(hits[0]["review"]["quote"], passage);
        assert_eq!(hits[1], other);
    }

    #[test]
    fn strong_scores_cannot_override_mismatched_subjects_or_changed_plans() {
        for (question, claim) in [
            (
                "Where can cyclists wash helmets?",
                "There is a water fountain near the entrance.",
            ),
            (
                "Which sizes can I choose from?",
                "Select the size in the application.",
            ),
            ("When does the studio reopen?", "The studio closes at noon."),
            (
                "Where do visitors hand in keys?",
                "The office issues keys at reception.",
            ),
            (
                "Where does the inn serve lunch?",
                "The inn serves brunch in the bar.",
            ),
            (
                "When does the winter term begin?",
                "The summer term begins in July.",
            ),
            (
                "Where was the meeting originally planned?",
                "The meeting moved to room 7.",
            ),
            (
                "Where do we leave full crates?",
                "Leave empty crates at the gate.",
            ),
            (
                "What do I need to use the exercise bikes?",
                "You need a key to use the rowing machines.",
            ),
        ] {
            let mut hits = vec![hit(claim, 11., 0.95), hit("Different event.", -10., 0.1)];
            annotate(question, &mut hits, |_, _| Ok(-5.)).unwrap();
            assert_eq!(hits[0]["review"]["recommended"], false);
            assert_eq!(hits[0]["review"]["quote"], claim);
        }
    }

    #[test]
    fn a_mismatched_detail_reduces_support() {
        let base = hit("Hikers return maps to the library.", 8., 0.82);
        let run = |score| {
            let mut hits = vec![base.clone(), hit("A different subject.", -9., 0.1)];
            annotate("Where do winter hikers return maps?", &mut hits, |q, _| {
                assert!(!q.contains("winter"));
                Ok(score)
            })
            .unwrap();
            hits[0]["review"]["supportScore"].as_f64().unwrap()
        };
        assert!(run(10.) < run(6.));
    }

    #[test]
    fn malformed_scores_skip_annotation_and_model_errors_propagate() {
        let mut no_review = vec![json!({"text":"empty"})];
        annotate("Where?", &mut no_review, |_, _| unreachable!()).unwrap();
        assert!(no_review[0].get("review").is_none());
        let mut hits = vec![hit("Lunch is at noon.", 10., 0.95)];
        assert!(annotate("When is Sunday lunch?", &mut hits, |_, _| Err(
            Error::Invalid("failed to rescore")
        ))
        .is_err());
        assert!(hits[0]["review"].get("recommended").is_none());
    }
}
