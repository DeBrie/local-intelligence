//! Bind a means to its own task. A second task in a purpose clause
//! cannot inherit the first task's instrument.
use super::{asserted, forms, plain_source, same, split};

#[derive(Clone, Copy)]
enum Kind<'a> {
    Specific(&'a str),
    Means,
    Tool,
    Device,
}

impl Kind<'_> {
    fn accepts(self, text: &str) -> bool {
        let mut words = text.split_whitespace();
        let Some(head) = words.next_back() else {
            return false;
        };
        const DEVICES: &str = "scale tablet camera phone scanner reader machine pump fan meter
            gauge thermometer printer sensor detector microscope telescope computer laptop timer
            recorder projector monitor radio drill torch flashlight magnet winch lock compass";
        const TOOLS: &str = "brush broom mop pen marker pencil chalk stamp seal knife scissors
            blade hammer saw clamp rope hook ruler tape wrench spanner screwdriver crowbar
            chisel scoop syringe lens shovel paddle wheelbarrow pliers scraper";
        const OTHER: &str = "cloth sponge soap water solution detergent towel cleaner powder paste
            wax oil paint label sticker tag card chart form map log ledger list app key code password
            glove bag box tray crate basket rack container dictionary spreadsheet software database
            adhesive string hose paper net filter wire board clipboard";
        let member = |list: &str| {
            list.split_whitespace().any(|word| {
                word == head
                    || head.strip_suffix('s') == Some(word)
                    || head.strip_suffix("es") == Some(word)
                        && (word.ends_with("sh") || word.ends_with("ch") || word.ends_with('x'))
            })
        };
        let identified = match self {
            Self::Specific(name) => {
                let modifiers = text.split_whitespace().take_while(|w| *w != head);
                name == head
                    && modifiers
                        .filter(|w| {
                            !matches!(
                                *w,
                                "a" | "an" | "the" | "some" | "his" | "her" | "their" | "its"
                            )
                        })
                        .any(|w| w.chars().all(char::is_alphabetic))
            }
            Self::Means => member(DEVICES) || member(TOOLS) || member(OTHER),
            Self::Tool => member(TOOLS) || member(DEVICES),
            Self::Device => member(DEVICES),
        };
        const EXCLUSIONS: &str = "of by for without on to from near his her another wrong using
            with in at before after during when than some any this that such";
        identified
            && words.clone().count() <= 4
            && words.all(|w| !EXCLUSIONS.split_whitespace().any(|excluded| w == excluded))
    }
}

// In "uses X to do Y" the verb itself identifies X as the means.
// A bare "with X" could name a companion or other circumstance, so
// reserve this open vocabulary for an explicit use and a complete task.
fn named_input(text: &str) -> bool {
    const EXCLUDE: &str = "something someone somebody anyone anything everyone nothing nobody
        it them those these that this its hers his their our your my another some other
        such many few one several various different any every same unspecified unnamed
        by to from for without in as of at through on with usually rarely sometimes often
        almost eventually reportedly allegedly apparently instead before after during";
    const GENERIC: &str = "method means way process substance material ingredient object
        thing item product device tool equipment apparatus machine resource technique
        instrument procedure aid help person people stuff kind type approach option";
    let mut words = text.split_whitespace();
    let Some(head) = words.next_back() else {
        return false;
    };
    head.len() > 1
        && words.count() <= 4
        && !GENERIC
            .split_whitespace()
            .any(|g| g == head || head.strip_suffix('s') == Some(g))
        && text.split_whitespace().all(|word| {
            word.chars().all(|c| c.is_alphabetic() || c == '-')
                && !EXCLUDE.split_whitespace().any(|e| word == e)
        })
}

struct Request<'a> {
    kind: Kind<'a>,
    actor: Option<&'a str>,
    past: bool,
}

impl Request<'_> {
    fn accepts(&self, actor: &str) -> bool {
        self.actor
            .map_or_else(|| plain_source(actor), |who| same(who, actor))
    }

    // "X uses Y to do Z" and "Y is used by X to do Z". An
    // anonymous passive cannot establish the identity of X.
    fn explicit(&self, claim: &str, task: &str) -> bool {
        let Some((main, purpose)) = split(claim, "to") else {
            return false;
        };
        let fits = |tool: &str| {
            let explicit = matches!(self.kind, Kind::Means) && named_input(tool);
            (self.kind.accepts(tool) || explicit) && same_task(task, purpose)
                || self.kind.accepts(tool) && named_action(task, purpose, tool)
        };
        let aux = if self.past {
            ["was used", "were used"]
        } else {
            ["is used", "are used"]
        };
        for verb in aux {
            if let Some(tool) = main.strip_suffix(verb).and_then(|s| s.strip_suffix(' ')) {
                return self.actor.is_none() && fits(tool);
            }
            if let Some((tool, tail)) = split(main, verb) {
                return fits(tool)
                    && tail
                        .strip_prefix("by ")
                        .is_some_and(|actor| self.accepts(actor));
            }
        }
        asserted(main, ["use", "uses", "used"], self.past)
            .is_some_and(|(who, tool)| self.accepts(who) && fits(tool))
    }

    fn with_tool(&self, claim: &str, task: &str) -> bool {
        let Some((event, tool)) = split(claim, "with").or_else(|| split(claim, "using")) else {
            return false;
        };
        if !self.kind.accepts(tool) {
            return false;
        }
        if let Some((base, object)) = task.split_once(' ') {
            if event.match_indices(' ').take(6).any(|(i, _)| {
                self.accepts(&event[..i])
                    && event[i + 1..].split_once(' ').is_some_and(|(verb, item)| {
                        super::inflected(base, verb, self.past) && same(object, item)
                    })
            }) {
                return true;
            }
        }
        forms().any(|(key, [base, _, _])| {
            after(task, base).is_some_and(|item| {
                forms().any(|(verb, form)| {
                    verb == key
                        && asserted(event, form, self.past)
                            .is_some_and(|(who, object)| self.accepts(who) && same(item, object))
                })
            })
        })
    }
}

fn after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.strip_prefix(prefix)?.strip_prefix(' ')
}

// The instrument itself can name an action. Keep both its
// explicit purpose and the target object, e.g. filtering to clean
// water does not establish that the filters heat the water.
fn named_action(request: &str, purpose: &str, tool: &str) -> bool {
    let Some((action, object)) = request.split_once(' ') else {
        return false;
    };
    let Some((goal, item)) = purpose.split_once(' ') else {
        return false;
    };
    matches!(
        (action, goal),
        ("filter", "clean" | "purify")
            | ("brush", "clean")
            | ("seal", "close")
            | ("label", "mark")
            | ("stamp", "mark")
    ) && tool.split_whitespace().last().is_some_and(|noun| {
        noun == action
            || noun.strip_suffix('s') == Some(action)
            || action == "brush" && noun == "brushes"
    }) && same(object, item)
}

fn same_task(request: &str, task: &str) -> bool {
    // With two explicit infinitives even an unfamiliar verb can be
    // aligned verbatim. Synonyms must occupy the predicate position.
    if request
        .split_once(' ')
        .zip(task.split_once(' '))
        .is_some_and(|((verb, item), (action, obj))| verb == action && same(item, obj))
    {
        return true;
    }
    forms().any(|(key, [base, _, _])| {
        after(request, base).is_some_and(|item| {
            forms().any(|(verb, [action, _, _])| {
                key == verb && after(task, action).is_some_and(|obj| same(item, obj))
            })
        })
    })
}

fn request_type(q: &str) -> Option<(Kind<'_>, bool, &str)> {
    if let Some((name, body)) = ["what kind of ", "what type of ", "which type of "]
        .iter()
        .find_map(|prefix| q.strip_prefix(prefix)?.split_once(' '))
    {
        if !matches!(
            name,
            "tool" | "device" | "equipment" | "material" | "ingredient" | "instrument" | "method"
        ) {
            return Some((Kind::Specific(name), false, body));
        }
    }
    [
        ("how ", Kind::Means, true),
        ("what tool ", Kind::Tool, false),
        ("which tool ", Kind::Tool, false),
        ("what device ", Kind::Device, false),
        ("which device ", Kind::Device, false),
        ("what ", Kind::Means, false),
    ]
    .into_iter()
    .find_map(|(p, k, h)| q.strip_prefix(p).map(|body| (k, h, body)))
}

pub(super) fn matches(q: &str, claim: &str) -> bool {
    let Some((kind, how, rest)) = request_type(q) else {
        return false;
    };
    let Some((aux, body)) = rest.split_once(' ') else {
        return false;
    };
    let past = matches!(aux, "did" | "was" | "were");
    if matches!(aux, "do" | "does" | "did") {
        if how {
            return body.match_indices(' ').take(6).any(|(i, _)| {
                let (who, task) = (&body[..i], &body[i + 1..]);
                Request {
                    kind,
                    actor: Some(who),
                    past,
                }
                .explicit(claim, task)
            });
        }
        let Some((who, task)) = split(body, "use to") else {
            return false;
        };
        let request = Request {
            kind,
            actor: Some(who),
            past,
        };
        return request.explicit(claim, task) || request.with_tool(claim, task);
    }
    if !matches!(aux, "is" | "are" | "was" | "were") {
        return false;
    }
    if how {
        let (event, actor) = split(body, "by").map_or((body, None), |(x, a)| (x, Some(a)));
        return forms().any(|(_, [base, _, part])| {
            event
                .strip_suffix(part)
                .and_then(|s| s.strip_suffix(' '))
                .is_some_and(|item| {
                    Request { kind, actor, past }.explicit(claim, &format!("{base} {item}"))
                })
        });
    }
    let Some((used, task)) = split(body, "to") else {
        return false;
    };
    let actor = match used {
        "used" => None,
        _ => {
            let Some(who) = used.strip_prefix("used by ") else {
                return false;
            };
            Some(who)
        }
    };
    let request = Request { kind, actor, past };
    request.explicit(claim, task) || request.with_tool(claim, task)
}

// The lexical matcher cannot distinguish "uses", "used" and "plans
// to use", or an object in the task from a modifier on that object.
// For these questions require the bound assertion above instead.
pub(in crate::grounding::query) fn requires_binding(question: &str, claim: &str) -> bool {
    let Some((_, how, body)) = request_type(question) else {
        return false;
    };
    let Some((aux, rest)) = body.split_once(' ') else {
        return false;
    };
    if !matches!(aux, "do" | "does" | "did" | "is" | "are" | "was" | "were") {
        return false;
    }
    if how {
        claim.contains(" to ")
            && claim
                .split_whitespace()
                .any(|w| matches!(w, "use" | "uses" | "used"))
    } else {
        rest.contains(" use to ")
            || rest.starts_with("used to ")
            || rest.starts_with("used by ") && rest.contains(" to ")
    }
}
