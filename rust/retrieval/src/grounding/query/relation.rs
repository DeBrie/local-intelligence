//! Equivalent predicates are local to an answer type. Resolve these before
//! checking the remaining anchors, including all names, IDs and qualifiers.
//! A weak match must never substitute for an unknown subject or predicate.
use super::Detail;
use std::collections::BTreeSet;

pub(super) fn align(
    kind: Detail,
    sentence: &str,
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
            if required.contains("until") && contains("until") {
                accept(
                    "at",
                    contains("beside") || contains("near") || contains("by"),
                );
            }
            accept("roof", contains("rooftop") && required.contains("weather"));
            accept(
                "place",
                contains("shop") && required.contains("hire") && contains("hire"),
            );

            if required.contains("sale") && contains("sell") {
                // A date when the named party buys something cannot be
                // used as that party's own sale date.
                let lower = sentence.to_lowercase();
                accept(
                    "sale",
                    [" sells ", " sell "].iter().any(|verb| {
                        lower.split_once(verb).is_some_and(|(seller, item)| {
                            !super::keywords(seller).is_disjoint(required)
                                && !super::keywords(item).is_disjoint(required)
                                && !item.contains(" to ")
                        })
                    }),
                );
            }
            if kind == Time && required.contains("stop") && required.len() >= 3 {
                // An end bound applies to the same activity. An opening
                // hour or the end of another activity cannot supply it.
                let lower = sentence.to_lowercase();
                if let Some((claim, end)) = lower.split_once(" until ") {
                    let claim = super::keywords(claim);
                    let same = required.iter().all(|w| w == "stop" || claim.contains(w))
                        && [
                            "sell", "serve", "accept", "take", "issue", "provide", "offer",
                        ]
                        .iter()
                        .any(|w| required.contains(*w));
                    accept(
                        "stop",
                        same && super::has_number_or_time(end, required, true),
                    );
                }
            }
            accept("practice", contains("rehearse"));
            accept("night", contains("evening"));
            accept(
                "now",
                contains("currently") || contains("move") && contains("has"),
            );
            if required.len() >= 3 && (contains("close") || contains("reopen")) {
                accept("work", contains("repair"));
            }
            if required.contains("first") || required.contains("last") {
                accept("boat", contains("sailing"));
            }
            accept("shut", contains("close"));
            accept("close", contains("shut"));
            accept("depart", contains("leave"));
            accept("leave", contains("depart"));
            accept(
                "deadline",
                contains("close")
                    || contains("due")
                    || contains("end")
                    || contains("until") && super::guard::cutoff(sentence)
                    || (contains("must") || contains("require"))
                        && (contains("by") || contains("within") || contains("before")),
            );
            accept("finish", contains("end"));
            accept("end", contains("finish"));
            accept("commence", contains("start") || contains("dès"));
            accept("start", contains("commence"));
            accept(
                "put",
                required.contains("out")
                    && required.contains("by")
                    && contains("must")
                    && contains("out")
                    && contains("by"),
            );
            // A completed return has no due date. Obligatory deadlines
            // can be phrased "must return by ..." or "return is due ...".
            accept(
                "due",
                required.contains("return")
                    && (contains("must") || contains("require"))
                    && (contains("by") || contains("before") || contains("within")),
            );
            accept("part", contains("départ"));
        }
        Frequency | Duration => {
            if kind == Frequency && contains("deliver") && sentence.to_lowercase().contains(" to ")
            {
                accept("take", true);
            }
            if kind == Duration
                && required.contains("take")
                && (contains("need") || contains("require"))
            {
                let lower = sentence.to_lowercase();
                // "X needs N days to do Y" describes elapsed time.
                // "X needs Y within N days" only supplies a deadline.
                let elapsed = [" needs ", " need ", " requires ", " require "].iter().any(|verb|
                    lower.split_once(verb).is_some_and(|(actor, tail)| {
                        tail.split_once(" to ").is_some_and(|(interval, task)|
                            !super::keywords(actor).is_disjoint(required)
                            && !super::keywords(task).is_disjoint(required)
                            && matches!(interval.split_whitespace().next(), Some(w) if super::is_number(w))
                            && super::has_number_or_time(interval,required,false)
                            && interval.split_whitespace().count() <= 3)
                    }));
                accept("take", elapsed);
            }
            accept("final", contains("last"));
            accept(
                "sealed",
                contains("unopened") && required.contains("exchange"),
            );

            accept("need", contains("require"));
            if kind == Duration {
                accept("save", contains("keep") || contains("retain"));
                if required.contains("slot")
                    && (required.contains("reservation") || required.contains("booking"))
                    && (contains("book") || contains("reserve"))
                    && super::guard::booking_interval(sentence)
                {
                    accept("booking", true);
                    accept("reservation", true);
                    accept("slot", true);
                    accept("one", true);
                }
                // Keeping a borrowed item asks about the duration of
                // the loan. An ability to hold it is not enough.
                if required.contains("borrow") && contains("borrow") && required.contains("keep") {
                    let lower = sentence.to_lowercase();
                    accept(
                        "keep",
                        [" can borrow ", " may borrow "].iter().any(|verb| {
                            lower.split_once(verb).is_some_and(|(actor, rest)| {
                                let actor = super::keywords(actor);
                                actor.is_subset(required)
                                    && !actor.is_empty()
                                    && rest.contains(" for ")
                            })
                        }),
                    );
                }
                accept(
                    "elapsed",
                    contains("last") || contains("take") || contains("duration"),
                );
                if required.contains("guided")
                    && required.contains("visit")
                    && contains("tour")
                    && !contains("self")
                    && !contains("unguided")
                    && !contains("independent")
                {
                    accept("visit", true);
                    accept("guided", true);
                }
            }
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
            if required.contains("seated") && contains("seated") {
                accept(
                    "people",
                    contains("guest")
                        || contains("visitor")
                        || contains("passenger")
                        || contains("person"),
                );
                accept(
                    "fit",
                    contains("hold") || contains("accommodate") || contains("capacity"),
                );
            }
            if required.contains("once") {
                accept("once", sentence.to_lowercase().contains(" at a time"));
            }
            accept("allow", contains("maximum") || contains("limit"));
            // A count per unit can be stated with an inverse predicate,
            // but both the scope and the transported noun must still match.
            accept("one", contains("per"));
            accept("travel", contains("carry") && contains("per"));
        }
        Amount => {
            if contains("refund") {
                accept("give", required.contains("back"));
                accept("back", required.contains("give"));
            }
            accept("refund", contains("give") && contains("back"));
            accept(
                "get",
                contains("receive")
                    && (required.contains("allowance") || required.contains("budget")),
            );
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
        Color => {
            // A colour question still needs a modifier attached to the
            // requested object. A marking is one use of that object.
            accept("use", required.len() >= 3 && contains("#instrument"));
        }
        RateUnit | Contents => {
            accept(
                "price",
                contains("fee") || contains("charge") || contains("cost"),
            );
            accept("charge", contains("price"));
            accept("fee", contains("price") || contains("charge"));
        }
        Place => {
            accept(
                "now",
                contains("currently") || contains("move") && (contains("has") || contains("have")),
            );
            accept("communal", contains("shared"));
            // A named class meeting is a group meeting. Do not extend
            // that equivalence to membership, fees, etc.
            if required.contains("meet") && required.len() >= 3 {
                accept("group", sentence.to_lowercase().contains(" class meets "));
            }
            if contains("store") || contains("keep") {
                accept("spare", contains("extra"));
                accept("extra", contains("spare"));
            }
            accept("served", contains("serve"));
            accept("serve", contains("served"));
            accept("belong", contains("store") || contains("keep"));
            if contains("see") && required.contains("watch") {
                accept("watch", true);
                // A passive event may be expressed as a noun after
                // "during". Do not infer it from an unrelated event.
                accept(
                    "being",
                    sentence
                        .to_lowercase()
                        .split_once(" during ")
                        .is_some_and(|(_, event)| {
                            event.split_whitespace().next().is_some_and(|word| {
                                let word = word.trim_end_matches(['.', '!', ';']);
                                word.ends_with("ing") && required.contains(super::lemma(word))
                            })
                        }),
                );
            }
            accept("employee", contains("staff"));
            accept("practice", contains("rehearse"));

            accept("playing", contains("#performance") && required.len() >= 3);
            accept("keep", contains("store"));
            accept("store", contains("keep"));
            accept("collect", contains("pickup"));
            accept("pickup", contains("collect"));
            accept(
                "leave",
                required.contains("return")
                    && contains("return")
                    && (contains("place") || contains("deposit") || contains("dropoff")),
            );
            accept("départ", contains("part") && contains("de"));
            accept(
                "dropoff",
                contains("return") || contains("deliver") || contains("submit"),
            );
        }
        Person => {
            if required.contains("pay") && contains("pay") {
                accept("additional", contains("extra"));
                accept("extra", contains("additional"));
            }
            if required.contains("reserve") && contains("keep") && contains("free") {
                let lower = sentence.to_lowercase();
                let allocation =
                    lower
                        .split_once(" free for ")
                        .is_some_and(|(claim, beneficiary)| {
                            (claim.contains(" keeps ") || claim.contains(" keep "))
                                && matches!(
                                    beneficiary.split_whitespace().next(),
                                    Some(
                                        "people"
                                            | "members"
                                            | "staff"
                                            | "visitors"
                                            | "guests"
                                            | "students"
                                            | "residents"
                                            | "patients"
                                            | "customers"
                                            | "employees"
                                    )
                                )
                        });
                accept("reserve", allocation);
                accept("at", allocation);
            }
            accept("permission", contains("approve"));
            accept("require", contains("must"));
        }
        PaymentMethod => {
            // The payment guard verifies both merchant and medium.
            accept("pay", contains("accept") || contains("take"));
            accept("accept", contains("take"));
            accept("outside", contains("outdoor"));
        }
        Method => {
            accept("book", contains("reserve"));
            accept("employee", contains("staff") && contains("reserve"));
            if required.contains("bicycle")
                && contains("bicycle")
                && contains("cargo")
                && required.contains("carry")
                && required.contains("good")
            {
                accept("carry", true);
                accept("good", true);
            }
        }
        Any => {
            if selection == Some("way") && required.contains("turn") {
                accept("way", super::guard::direction(sentence));
            }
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
            if required.len() >= 3 {
                accept("pick", contains("choose") && !required.contains("up"));
                // An assignment by lottery or by another selection
                // mechanism explicitly describes how a decision is made.
                accept(
                    "decide",
                    contains("assign")
                        && sentence
                            .to_lowercase()
                            .split_once(" by ")
                            .is_some_and(|(_, method)| {
                                !super::has_number_or_time(method, required, true)
                            }),
                );
            }
            accept("stay", contains("remain"));
        }
        _ => {}
    }
    words.extend(additions);
}
