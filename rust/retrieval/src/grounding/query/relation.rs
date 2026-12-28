//! Equivalent predicates are local to an answer type. Resolve these before
//! checking the remaining anchors, including all names, IDs and qualifiers.
//! A weak match must never substitute for an unknown subject or predicate.
use super::Detail;
use std::collections::BTreeSet;

pub(super) fn align(
    kind: Detail,
    selection: Option<&str>,
    required: &BTreeSet<String>,
    words: &mut BTreeSet<String>,
) {
    use Detail::*;
    if required.is_subset(words) {
        return;
    }
    // Directional rules: map corroborating evidence to the query term,
    // without extending the vocabulary of future queries or chaining rules.
    let contains = |w: &str| words.contains(w);
    let mut additions = Vec::new();
    let mut accept = |key: &str, attested: bool| {
        if attested && required.contains(key) && !contains(key) {
            additions.push(key.to_owned());
        }
    };
    match kind {
        Time | Clock => {
            accept("shut", contains("close"));
            accept("close", contains("shut"));
            accept("depart", contains("leave"));
            accept("leave", contains("depart"));
            accept(
                "deadline",
                contains("close") || contains("due") || contains("end"),
            );
            // A completed return has no due date. Obligatory deadlines
            // can be phrased "must return by ..." or "return is due ...".
            accept(
                "due",
                required.contains("return")
                    && (contains("must") || contains("require"))
                    && (contains("by") || contains("before") || contains("within")),
            );
            accept("commence", contains("dès"));
            accept("part", contains("départ"));
        }
        Frequency | Duration => {
            accept("need", contains("require"));
            // A bounded delay relative to an event: "within N ... of X".
            accept(
                "after",
                contains("within")
                    && !["before", "prior", "preceding", "until"]
                        .iter()
                        .any(|k| contains(k)),
            );
        }
        Count => {
            accept("allow", contains("maximum") || contains("limit"));
            // A count per unit can be stated with an inverse predicate,
            // but both the scope and the transported noun must still match.
            accept("one", contains("per"));
            accept("travel", contains("carry") && contains("per"));
        }
        Amount => {
            accept("charge", contains("cost") || contains("price"));
            accept("cost", contains("charge") || contains("price"));
            accept("price", contains("charge") || contains("cost"));
            accept("pay", contains("owe"));
            accept("per", contains("one"));
            // Preserve daily/monthly/annual scope and the recipient.
            for (period, rate) in [("day", "daily"), ("month", "monthly"), ("year", "annual")] {
                if contains(rate) {
                    accept(period, required.contains("per"));
                    accept("per", required.contains(period));
                }
            }
        }
        Place => {
            accept("keep", contains("store"));
            accept("store", contains("keep"));
            accept("départ", contains("part") && contains("de"));
            accept(
                "dropoff",
                contains("return") || contains("deliver") || contains("submit"),
            );
        }
        Person => {
            accept("permission", contains("approve"));
            accept("require", contains("must"));
        }
        Any => {
            if matches!(
                selection,
                Some("gate" | "route" | "entrance" | "exit" | "lane" | "platform")
            ) {
                accept("handle", contains("use"));
            }
            accept("include", contains("attach"));
            accept("need", contains("must") || contains("require"));
            accept(
                "take",
                contains("bring") && (contains("must") || contains("require")),
            );
            accept("stay", contains("remain"));
        }
        _ => {}
    }
    words.extend(additions);
}
