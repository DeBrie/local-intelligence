mod common;
use common::answer;

fn exact(q: &str, s: &str) {
    let result = answer(q, s);
    assert_eq!(result["sources"][0]["text"], s, "{q}: {result}");
}
fn decline(q: &str, s: &str) {
    let result = answer(q, s);
    assert_eq!(result["status"], "no_match", "{q}: {result}");
}

#[test]
fn shared_actions_bind_in_both_voices() {
    let active = "The agency records the entry permits in the lobby.";
    let passive = "The entry permits are recorded by the agency in the lobby.";
    exact("Where are the entry permits logged by the agency?", active);
    exact("Where does the agency log the entry permits?", passive);
    decline("Where does the library log the entry permits?", passive);
    decline("Where did the agency log the entry permits?", passive);
    decline(
        "Where are the permits recorded?",
        "The permits are recorded by the tourist office.",
    );
    decline(
        "Where are the entry permits logged by the agency?",
        "The agency records the entry permits at noon.",
    );
    decline("Where are the entry permits logged by the agency?","The agency records the entry permits in the lobby. The agency records the entry permits in the garden.");
}
#[test]
fn match_regular_verbs_and_explicit_scope() {
    exact(
        "When did Alicia varnish the chairs?",
        "On Tuesday, Alicia varnished the chairs.",
    );
    exact(
        "Where did the botanist transplant the orchids?",
        "The botanist transplanted the orchids in the north garden.",
    );
    exact(
        "Who checks the stools at the clinic?",
        "At the clinic, Denis inspects the stools.",
    );
    exact(
        "When does the board gather?",
        "The board meets on the first Friday of each quarter.",
    );
    decline(
        "When did Alicia varnish the chairs?",
        "Alicia might have varnished the chairs on Tuesday.",
    );
    decline(
        "Where did the botanist transplant the orchids?",
        "The botanist transplanted the orchids in [REDACTED].",
    );
    decline(
        "Who checks the stools at the hospital?",
        "At the clinic, Denis inspects the stools.",
    );
    decline(
        "When did the curator repaint the shelf?",
        "The curator repaints the shelf each Friday.",
    );
}
#[test]
fn bind_parties_in_transfers() {
    exact(
        "What did the runners receive from the club?",
        "The club awarded medals to the runners.",
    );
    exact(
        "Who gets a red badge from the council?",
        "The council issues a red badge to each volunteer.",
    );
    exact(
        "Who lent the coach a map?",
        "The coach borrowed a map from the station manager.",
    );
    exact(
        "What does each visitor get from the museum?",
        "The museum gives each visitor a ticket.",
    );
    exact(
        "What do the interns receive from the office?",
        "The office supplies the interns with badges.",
    );
    decline(
        "What did the club receive from the runners?",
        "The club awarded medals to the runners.",
    );
    decline(
        "What did the runners receive from the club?",
        "The club sent medals to the runners.",
    );
    decline(
        "Who lent the coach a map?",
        "The coach bought a map from the station manager.",
    );
    decline(
        "What do the interns receive from the office?",
        "The office lends each intern a badge.",
    );
    decline(
        "Who receives a red badge from the council?",
        "The council issues a red badge to the clerk if authorized.",
    );
}
#[test]
fn keep_arguments_and_dependent_clauses_separate() {
    let event = "The baker logs filled orders in the ledger so staff can identify missing orders.";
    decline("Where does the baker log missing orders?", event);
    exact("Where does the baker log filled orders?", event);
    exact("What delayed the match?", "A storm postponed the match.");
    decline("What delayed the storm?", "A storm delayed the match.");
    decline("What damaged the fence?", "A damaged fence caused a delay.");
    decline(
        "Who did Lea consult about housing?",
        "Pilar consulted Lea about housing.",
    );
    decline(
        "When did Lee rent the trailer from Pat?",
        "Pat rented the trailer from Lee on Thursday.",
    );
    decline(
        "How did Dana obtain the photos from Robin?",
        "Robin obtained Dana's photos from her via email.",
    );
    decline(
        "How long after lunch did the team finish the repairs?",
        "The team started the repairs two hours after lunch.",
    );
}

#[test]
fn compositional_paraphrases_without_a_listed_verb() {
    exact(
        "When did Hugo varnish the frame?",
        "The frame was varnished by Hugo on Tuesday.",
    );
    exact(
        "Where was the tent waterproofed by the crew?",
        "The crew waterproofed the tent in the shed.",
    );
    decline(
        "When does Hugo varnish the frame?",
        "The frame was varnished by Hugo on Tuesday.",
    );
    decline(
        "Where was the tent waterproofed?",
        "The tent was waterproofed by the council office.",
    );
    exact(
        "What did Mina use to tint the panels?",
        "Mina tinted the panels with blue paint.",
    );
    exact(
        "What does the factory use to filter air?",
        "The factory uses carbon filters to purify the air.",
    );
    decline(
        "What does the factory use to filter air?",
        "The factory uses carbon filters to purify water.",
    );
    decline(
        "What does the factory use to filter air?",
        "The factory uses carbon filters to heat the air.",
    );
    exact(
        "What can the volunteers borrow from the club?",
        "The club lends cameras to volunteers.",
    );
    decline(
        "What can the club borrow from the volunteers?",
        "The club lends cameras to volunteers.",
    );
}

#[test]
fn explicit_materials_need_a_bound_task() {
    exact(
        "What does the kitchen use to thicken soup?",
        "The kitchen uses rice flour to thicken the soup.",
    );
    exact(
        "How did the restorer seal the wood?",
        "The restorer used beeswax to seal the wood.",
    );
    decline(
        "What device does the kitchen use to thicken soup?",
        "The kitchen uses rice flour to thicken the soup.",
    );
    decline(
        "What does the kitchen use to thicken soup?",
        "The kitchen uses another ingredient to thicken the soup.",
    );
    decline(
        "What does the kitchen use to thicken soup?",
        "The kitchen uses rice flour to thicken sauce.",
    );
    decline(
        "What did the restorer use to seal the wood?",
        "The restorer used it to seal the wood.",
    );
}

#[test]
fn move_only_the_same_context_across_an_assertion() {
    exact(
        "During orientation, what does Rowan use to check the cards?",
        "Rowan uses a handheld scanner to inspect the cards during orientation.",
    );
    exact(
        "What does the library use to seal envelopes in April?",
        "In April, the library uses paper tape to seal envelopes.",
    );
    exact(
        "On Tuesdays, where does the committee gather?",
        "The committee meets in the assembly hall on Tuesdays.",
    );
    exact(
        "What kind of brush did Ali use to polish the spoons?",
        "Ali polished the spoons with a soft brush.",
    );
    decline(
        "What kind of brush did Ali use to polish the spoons?",
        "Ali polished the spoons with a brush.",
    );
    decline(
        "During orientation, what does Rowan use to check the cards?",
        "Rowan uses a handheld scanner to inspect the cards after orientation.",
    );
    decline(
        "In April, what does the library use to seal envelopes?",
        "In April, the library might use paper tape to seal envelopes.",
    );
    decline(
        "On Fridays, where does the committee gather?",
        "The committee meets in the assembly hall on Tuesdays.",
    );
    decline(
        "On Tuesdays, where does the committee gather?",
        "The committee meets in the assembly hall on Tuesdays for trial members only.",
    );
}

#[test]
fn preposed_qualifiers_cannot_hide_a_role_swap() {
    let shipped = "Scott sent an invoice to Leo by mail in July.";
    decline("In July, how did Leo send Scott an invoice?", shipped);
    decline(
        "During the course, who taught Carmen to carve wood?",
        "Carmen taught Hugo to carve wood during the course.",
    );
    decline(
        "On Friday, who explained the rules to Sara in class?",
        "In class, Sara explained the rules to Milo on Friday.",
    );
    exact(
        "Because of floods, what day did the school move the play to?",
        "The school moved the play to Friday because of floods.",
    );
}
