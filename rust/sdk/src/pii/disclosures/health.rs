//! Only mask conditions actually stated in the text. A medication never
//! implies a diagnosis, and a general description of a treatment is public.
use super::{pattern, subject, LazyLock, Regex, AGE, DATE, NAME, PERSON, WORD};

fn condition(text: &str, start: usize, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static VALUE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            r"^(?:(?:type|stage|grade) (?:[0-9]?[0-9][a-d]?|[iv]+) )?{WORD}(?:[0-9]+)?(?: {WORD}){{0,5}}\b"
        ))
    });
    static STOP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i) (?:and|but|or|when|while|before|after|since|until|during|because|",
            r"which|that|for|at|in|on|by|to|from|with|last|this|back|earlier|recently|",
            r"yesterday|today|tomorrow|private|confidential|secret|hidden|away|out|",
            r"under|is|was|has|had|remains|made|means|requires|affects|please)\b"
        ))
        .unwrap()
    });
    static NON_VALUE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(concat!(
            r"^(?:a|an|the|some|any|one|two|three|four|five|six|seven|eight|nine|ten|",
            r"days?|weeks?|months?|years?|hours?|life|now|today|tomorrow|too|as|over|",
            r"nearly|about|more|less|several|many|not|no|unknown|pending|unclear|",
            r"none|enter|example|please|see|private|confidential|missing|unconfirmed|correct|wrong|incorrect|still|being|",
            r"this|that|another|it|me|him|her|them|myself|work|school|travel)\b"
        ))
    });
    if let Some(found) = VALUE.find(&text[start..]) {
        let raw = found.as_str();
        let value = STOP.find(raw).map_or(raw, |stop| &raw[..stop.start()]);
        if !NON_VALUE.is_match(value) {
            emit(start, start + value.len(), "custom");
        }
    }
}

// "I have" or "I live with" is weak evidence. Restrict those constructions
// to an explicit condition name rather than masking arbitrary noun phrases.
const CONDITION: &str = concat!(
    r"(?:(?:type (?:[12]|ii?) )?diabetes|asthma|epilepsy|multiple sclerosis|",
    r"low vision|vision loss|hearing loss|high blood pressure|hypertension|(?:(?:rheumatoid|psoriatic|juvenile) )?arthritis|osteoarthritis|migraines?|chronic pain|sciatica|stroke|heart attack|",
    r"depression|anxiety(?: disorder)?|bipolar disorder|panic attacks?|",
    r"scoliosis|co?eliac disease|copd|(?:chronic )?(?:obstructive pulmonary|kidney|liver) disease|osteoporosis|concussion|pneumonia|cancer|heart disease|kidney disease|endometriosis|eczema|",
    r"adhd|ptsd|ocd|hiv|autism|dyslexia|dyspraxia|dyscalculia|crohn['’]s disease|parkinson['’]s disease)"
);

pub(super) fn scan(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static PERSONAL: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        let subject = subject();
        let patient =
            format!(r"(?:{subject} (?:am|is|are|was|were)|i['’]m|(?:he|she)['’]s|they['’]re)");
        let owner = format!(r"(?:my|his|her|their|{PERSON}['’]s)");
        let severity = r"(?:(?:severe|serious|mild|life-threatening|chronic|recurring) )?";
        let boundary = r"\b(?:[.,;!?]|$| (?:and|but|since|for|which|that|too|before|after|until|during|when|last|at|in|to|from|has|is|was|are|were|yesterday|today|tomorrow|next|makes?|made|causes?|means|affects?|prevents?|limits?)\b)";
        // Require both a personal test name and a measured result. No
        // clinical interpretation is applied to the number or its units.
        let test = concat!(
            r"(?:hba1c|a1c|(?:fasting )?blood (?:glucose|sugar)|glucose|",
            r"(?:(?:hdl|ldl|total) )?cholesterol|ldl|hdl|triglycerides|",
            r"ha?emoglobin|ferritin|creatinine|vitamin d|tsh)"
        );
        let units = r"(?:mmol/mol|mmol/l|mg/dl|g/dl|g/l|ng/ml|µg/l|µmol/l|miu/l|%)";
        let referral = format!(
            r"(?:{patient} (?:on (?:the |a )?(?:waiting list|waitlist)|scheduled|booked|waiting)|(?:put|placed|added) (?:me|him|her|them) on (?:the |a )?(?:waiting list|waitlist)|(?:booked|scheduled) (?:me|him|her|them)) for"
        );
        let procedure = concat!(
            r"(?:(?:hip|knee|joint|shoulder|heart valve) replacement|",
            r"(?:heart|back|knee|hip|shoulder|cataract|spinal|bypass|eye|dental) surgery|dental implants?|",
            r"(?:kidney|heart|liver|lung|bone marrow) transplant|",
            r"colonoscopy|endoscopy|mammogram|biopsy|ultrasound|(?:blood|urine|pregnancy|hiv) test|",
            r"(?:mri|ct|pet)(?: scan)?|ivf|chemotherapy|radiotherapy|dialysis|physiotherapy|immunotherapy)"
        );
        let specialty = concat!(
            r"(?:oncology|cardiology|neurology|psychiatry|fertility|ivf|",
            r"antenatal|prenatal|maternity|gyna?ecology|urology|ha?ematology|",
            r"rheumatology|dermatology|mental health|counselling|therapy)"
        );
        let pressure = r"[0-9]{2,3}[ \t]*(?:/|over)[ \t]*[0-9]{2,3}";
        // Only a personally scheduled procedure links a weekday to care.
        let day = r"(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday)s?";
        let schedule = r"(?:is|was|will be|starts?|takes place|(?:is |was )?(?:scheduled|booked)) (?:on |for |every |next )?";
        let aid = r"(?:an? |my |his |her |their )?(?:(?:powered|electric|motorised|motorized|manual) )?(?:wheelchair|mobility scooter|hearing (?:loop|aids?)|walking frame|white cane|screen reader)";
        // Allow the patient to give an age before continuing the same
        // assertion. Never bridge an arbitrary clause to find a condition.
        let person = format!(r"(?:{subject}|mum|mom|dad|child)");
        let age =
            format!(r"(?:{AGE}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)");
        let aged = format!(r"(?:{patient}|{person} (?:is|was)) {age}(?: years? old)?(?: and|,)");
        let allergen = format!(r"({WORD}(?: {WORD})??)");
        let body = r"(?:ankle|arm|leg|hip|foot|wrist|shoulder|hand|knee|back|elbow|rib|finger|toe|neck|nose)";
        let cause = format!(
            r"(?:an? |{owner} )?(?:{severity}{CONDITION}|{body} (?:injury|fracture|operation)|{procedure})"
        );
        let month = r"(?:january|february|march|april|may|june|july|august|september|october|november|december)";
        vec![
            pattern(&format!(
                r"(?:{patient}|{aged}|(?:{person} (?:has|have)|(?:i|they)['’]ve|(?:he|she)['’]s) (?:just |recently )?been) ((?:on (?:sick|medical) leave after|(?:recently )?discharged (?:after|following)|recovering from) {cause}){boundary}"
            )),
            pattern(&format!(
                r"(?:{person}|{aged}) ((?:uses?|needs?|requires?) {aid} (?:after|following|because of) {cause}){boundary}"
            )),
            pattern(&format!(
                r"({procedure} (?:after|following|for) {owner} (?:{body} (?:injury|fracture|operation)|{CONDITION})){boundary}"
            )),
            pattern(&format!(
                r"{person} ((?:broke|sprained|fractured|injured|dislocated|twisted) {owner} (?:left |right )?{body})\b"
            )),
            pattern(&format!(
                r"{owner} ({CONDITION} (?:cream|ointment|medication)|dental implants?)\b(?:[.,;!?]|$| (?:needs?|costs?|sent|delivered|is|was|has|and|for|to)\b)"
            )),
            pattern(&format!(
                r"({aid}) cost(?:s)? (?:me|him|her|them) (?:[£$€]|[0-9])"
            )),
            pattern(&format!(
                r"{owner} ((?:(?:missed|cancell?ed|upcoming) {procedure}|{CONDITION} (?:counsell?ing|therapy)) (?:appointments?|visits?|sessions?)){boundary}"
            )),
            pattern(&format!(
                r"{subject} (?:use[sd]?|need[sd]?|require[sd]?|rely on|relies on) ({aid})\b"
            )),
            pattern(&format!(
                r"{subject} (?:use[sd]?|need[sd]?|require[sd]?) {aid} and (?:use[sd]?|need[sd]?|require[sd]?) ({aid})\b"
            )),
            // Personal use of an aid is explicit. No inference about the
            // user's health or disability is needed.
            pattern(&format!(
                r"{owner} ((?:insulin|adrenaline) (?:pen|pump|injector)|glucose monitor|hearing aids?|wheelchair|mobility scooter|(?:guide|assistance|service|hearing) dog|asthma inhaler|cpap machine)\b"
            )),
            pattern(&format!(
                r"(?:{subject} (?:came|went|goes|go)(?: in)? for|{patient} (?:due|scheduled|going) to have) (?:an? |the )?({procedure})(?: on ({DATE}))?{boundary}"
            )),
            pattern(&format!(
                r"{owner} (?:recent |next |last )?({specialty} (?:appointments?|consultations?|referrals?|visits?|sessions?))\b"
            )),
            pattern(&format!(
                r"{owner} (?:recent |new |formal )?({severity}{CONDITION} diagnosis)\b"
            )),
            pattern(&format!(
                r"{patient} (?:currently |still )?(?:having|receiving|undergoing) (?:an? )?({procedure}){boundary}"
            )),
            pattern(&format!(
                r"{owner} ({procedure})(?: sessions?| appointments?| treatment)? {schedule}({day}(?: (?:morning|afternoon|evening|night)s?)?)\b"
            )),
            pattern(&format!(
                r"{owner} (?:latest |last |recent )?{test}(?: result| level| reading)? (?:was|is|measured|came back at|came in at|rose to|fell to) ([0-9]+(?:[.,][0-9]+)?[ \t]*{units})(?:$|[^\w/])"
            )),
            pattern(&format!(
                r"{referral} (?:an? |the )?({procedure}){boundary}"
            )),
            pattern(&format!(
                r"(?:{owner}|(?:{person}|{aged}) (?:have|has|suffers? from|lives? with)) ({severity}{CONDITION}(?: (?:has |have |had )?(?:flared up|returned|worsened|improved|come back|recurred))?){boundary}"
            )),
            pattern(&format!(
                r"{owner} (?:blood pressure|bp)(?: (?:reading|measured|checked|was|is|again|twice|and|got|read|reads|showed|came|in|at|of|today|yesterday|now)){{0,6}}[ :=]+({pressure}(?: ?mmhg)?)\b"
            )),
            // A generic reading needs both a personal link and the units.
            pattern(&format!(
                r"(?:{owner} (?:latest |last |home )?reading|reading {subject} (?:took|got|recorded))(?: at home| today| yesterday)? (?:was|is|showed|came in at) ({pressure} ?mmhg)\b"
            )),
            pattern(&format!(
                r"{patient} (?:currently |now )?((?:[0-9]{{1,2}} (?:weeks?|months?) )?pregnant|expecting a baby(?: in {month}(?: [12][0-9]{{3}})?)?)\b"
            )),
            pattern(&format!(
                r"(?:(?:{person}|{aged}) (?:have|has|had) (?:an? )?|{owner} )({severity}(?:(?:{WORD} ){{1,3}}?allerg(?:y|ies)|allerg(?:y|ies) to {WORD})){boundary}"
            )),
            // In a coordinated list, protect each item and leave the
            // public prompt and separators readable. A new clause ends it.
            pattern(&format!(
                r"{patient} (?:severely |highly )?(?:allergic to {allergen}(?:, {allergen})?(?:,? and | or ){allergen}\b(?:[.!?;]|$)|(allergic to {WORD}(?: {WORD})??){boundary})"
            )),
        ]
    });
    for rule in PERSONAL.iter() {
        for found in rule.captures_iter(text) {
            for value in found.iter().skip(1).flatten() {
                emit(value.start(), value.end(), "custom");
            }
        }
    }
    // Limit short field labels to an explicitly clinical form. The same
    // words appear in public course materials and technical fault reports.
    static HISTORY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?im)^[ \t]*(?:medical history|patient history|patient record|clinical history)[: \t]*\r?$").unwrap()
    });
    static FIELD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?im)^[ \t]*(?:diagnosis|allergies|allergy|medical condition)[ \t]*:[ \t]*")
            .unwrap()
    });
    for cue in FIELD.find_iter(text) {
        let start = text.ceil_char_boundary(cue.start().saturating_sub(256));
        if HISTORY.is_match(&text[start..cue.start()]) {
            condition(text, cue.end(), emit);
        }
    }
    static DIAGNOSIS: LazyLock<Regex> = LazyLock::new(|| {
        let owner = format!(r"(?:my|your|his|her|their|{PERSON}['’]s|{NAME}['’]s)");
        let subject = subject();
        let patient = format!(
            r"(?:(?:{subject}|{NAME}) (?:am|is|was|were|has been|have been)|i['’]m|(?:he|she)['’]s|(?:i|they)['’]ve been)"
        );
        pattern(&format!(
            r"(?:{owner} (?:recent |new |medical )?diagnosis (?:of|is|was)|{patient} (?:recently |first |just |finally |formally |initially |eventually )?(?:diagnosed with|(?:being )?treated for|receiving treatment for|hospitali[sz]ed for)|diagnosed (?:me|him|her|them) with|{subject} received treatment for) (?:my |his |her |their |an? )?"
        ))
    });
    for cue in DIAGNOSIS.find_iter(text) {
        condition(text, cue.end(), emit);
    }

    // A prescription or a measured dose can introduce an unfamiliar name.
    // With only "take" or "on", insist on a medication name or ending.
    static TREATMENT: LazyLock<Regex> = LazyLock::new(|| {
        let subject = subject();
        let patient = format!(r"(?:{subject}|{NAME})");
        let prescribed = format!(
            r"(?:{patient} (?:was|is|has been|have been) (?:recently )?prescribed|prescribed (?:me|him|her|them)|(?:my|his|her|their) (?:prescription for|medication is))"
        );
        let taking = format!(
            r"(?:{patient} (?:takes?|took|started taking|(?:am|is|are|was|has been|have been) (?:taking|on))|(?:i['’]m|(?:he|she)['’]s|they['’]re) (?:taking|on))"
        );
        let dose = r"[0-9]+(?:[.,][0-9]+)?[ \t]?(?:mg|mcg|µg|ml|units?)";
        pattern(&format!(
            r"(?:(?P<prescribed>{prescribed})|{taking}|(?:put|started|switched) (?:me|him|her|them) (?:on|to)) (?:(?P<dose>{dose}) (?:of )?)?(?P<drug>{WORD})(?: (?P<strength>{dose})\b)?"
        ))
    });
    static DRUG: LazyLock<Regex> = LazyLock::new(|| {
        pattern(concat!(
            r"^(?:[a-z]{2,}(?:pril|sartan|olol|statin|prazole|cillin|profen|",
            r"oxetine|traline|lafaxine|zepam|zolam|formin|mycin|cycline|",
            r"gliptin|glutide|mab|xaban|pram|tadine|cortisone|buterol)|",
            r"aspirin|paracetamol|acetaminophen|insulin|lithium|warfarin|",
            r"prednisone|levothyroxine|gabapentin|tramadol|morphine|naproxen)$"
        ))
    });
    static NON_DRUG: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"^(?:a|an|the|my|his|her|their|some|no|more|less|it|this|that|by|to|for|in|on|at|as|with|daily|medication|medicine|treatment|rest|exercise|therapy|bed|physical)$",
        )
    });
    static REASON: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^ (?:for|to treat|to manage|to control) (?:my |his |her |their )?")
            .unwrap()
    });
    static EXPLICIT_REASON: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i)^ (?:for|to treat|to manage|to control) (?:my |his |her |their )?{CONDITION}\b"
        ))
        .unwrap()
    });
    for found in TREATMENT.captures_iter(text) {
        let drug = found.name("drug").unwrap();
        let end = found.get(0).unwrap().end();
        let explicit = found.name("prescribed").is_some()
            || found.name("dose").is_some()
            || found.name("strength").is_some()
            || EXPLICIT_REASON.is_match(&text[end..]);
        if NON_DRUG.is_match(drug.as_str()) || (!explicit && !DRUG.is_match(drug.as_str())) {
            continue;
        }
        let start = found.name("dose").map_or(drug.start(), |m| m.start());
        emit(start, end, "custom");
        if let Some(reason) = REASON.find(&text[end..]) {
            condition(text, end + reason.end(), emit);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn clinical_forms_and_direct_accessibility_requests() {
        for (text, expected) in [
            (
                "I use a manual wheelchair and need a hearing aid.",
                vec!["a manual wheelchair", "a hearing aid"],
            ),
            ("The library offers a hearing loop.", vec![]),
            (
                "Patient history\nDiagnosis: hay fever\nAllergies: latex",
                vec!["hay fever", "latex"],
            ),
            (
                "Medical history\nDiagnosis: pending\nAllergies: none",
                vec![],
            ),
            ("She is allergic to milk and eggs.", vec!["milk", "eggs"]),
            (
                "I am allergic to wheat, nuts and tree pollen.",
                vec!["wheat", "nuts", "tree pollen"],
            ),
            ("I have psoriatic arthritis.", vec!["psoriatic arthritis"]),
            (
                "My father has chronic kidney disease.",
                vec!["chronic kidney disease"],
            ),
            ("Incident report\nDiagnosis: failed disk", vec![]),
        ] {
            let mut found = Vec::new();
            super::scan(text, &mut |a, b, _| found.push(&text[a..b]));
            assert_eq!(found, expected, "{text}");
        }
    }

    #[test]
    fn explicit_conditions_and_prescriptions() {
        for (text, expected) in [
            (
                "I’m taking sertraline for panic attacks and feel better.",
                vec!["sertraline", "panic attacks"],
            ),
            (
                "She kept her diagnosis of bipolar disorder private.",
                vec!["bipolar disorder"],
            ),
            (
                "🌿 The patient was diagnosed with type 2 diabetes last year.",
                vec!["type 2 diabetes"],
            ),
            (
                "I’ve been diagnosed with Crohn’s disease.",
                vec!["Crohn’s disease"],
            ),
            (
                "I take insulin for three months each year.",
                vec!["insulin"],
            ),
            (
                "He was prescribed 10 mg of Zedaline to manage his nerve pain.",
                vec!["10 mg of Zedaline", "nerve pain"],
            ),
            ("My physician prescribed me Tervax.", vec!["Tervax"]),
            ("I have asthma.", vec!["asthma"]),
            (
                "Her chemotherapy appointment was scheduled for Monday afternoon.",
                vec!["chemotherapy", "Monday afternoon"],
            ),
            (
                "My dialysis starts on Tuesdays.",
                vec!["dialysis", "Tuesdays"],
            ),
            (
                "The doctor started him on metformin 250 mg last week.",
                vec!["metformin 250 mg"],
            ),
            ("They switched me to insulin.", vec!["insulin"]),
            (
                "Her latest HbA1c result came back at 42 mmol/mol yesterday.",
                vec!["42 mmol/mol"],
            ),
            ("My blood glucose was 5.4 mmol/L.", vec!["5.4 mmol/L"]),
            ("Our vet checked my assistance dog.", vec!["assistance dog"]),
            ("She put her insulin pump away.", vec!["insulin pump"]),
            ("He went for a urine test today.", vec!["urine test"]),
            (
                "I am scheduled to have a biopsy on 19 October.",
                vec!["biopsy", "19 October"],
            ),
            ("I’m still tired after my stroke.", vec!["stroke"]),
            (
                "Her latest reading was 108 over 65 mmHg.",
                vec!["108 over 65 mmHg"],
            ),
            (
                "The reading he recorded yesterday was 127/79mmHg.",
                vec!["127/79mmHg"],
            ),
            ("His epilepsy prevents him from driving.", vec!["epilepsy"]),
            (
                "His new dyspraxia diagnosis came yesterday.",
                vec!["dyspraxia diagnosis"],
            ),
            (
                "She is undergoing radiotherapy until June.",
                vec!["radiotherapy"],
            ),
            (
                "Please postpone my cardiology consultation.",
                vec!["cardiology consultation"],
            ),
            (
                "I left early for my fertility appointment.",
                vec!["fertility appointment"],
            ),
            ("His A1C is 6.7%.", vec!["6.7%"]),
            (
                "The clinic placed him on a waiting list for knee surgery.",
                vec!["knee surgery"],
            ),
            ("I’m booked for an MRI scan in May.", vec!["MRI scan"]),
            (
                "I mentioned I have type 1 diabetes during a call.",
                vec!["type 1 diabetes"],
            ),
            (
                "His sister was finally diagnosed with eczema.",
                vec!["eczema"],
            ),
            (
                "We discussed my severe latex allergy before lunch.",
                vec!["severe latex allergy"],
            ),
            (
                "They checked her blood pressure again and got 123/87 at noon.",
                vec!["123/87"],
            ),
            (
                "My BP reading was 120 over 74 mmHg.",
                vec!["120 over 74 mmHg"],
            ),
            ("I asked about my migraines before work.", vec!["migraines"]),
            (
                "She has a severe shellfish allergy.",
                vec!["severe shellfish allergy"],
            ),
            (
                "I am allergic to bee stings.",
                vec!["allergic to bee stings"],
            ),
            (
                "I’m 14 weeks pregnant and due in May.",
                vec!["14 weeks pregnant"],
            ),
            ("She is pregnant until further notice.", vec!["pregnant"]),
            ("I take Tervax for migraines.", vec!["Tervax", "migraines"]),
            (
                "She takes metformin 500 mg daily.",
                vec!["metformin 500 mg"],
            ),
            (
                "I am being treated for stage III lung cancer.",
                vec!["stage III lung cancer"],
            ),
        ] {
            let mut values = Vec::new();
            super::scan(text, &mut |a, b, _| values.push(&text[a..b]));
            assert_eq!(values, expected, "{text}");
        }
    }

    #[test]
    fn personal_recovery_details_end_at_the_health_clause() {
        for (text, expected) in [
            ("His eczema has worsened since May.", "eczema has worsened"),
            (
                "My panic attacks have returned and I can't sleep.",
                "panic attacks have returned",
            ),
            (
                "I'm 42, on medical leave after knee surgery, and renting.",
                "on medical leave after knee surgery",
            ),
            (
                "Dad is 71 and needs a walking frame after a hip fracture.",
                "needs a walking frame after a hip fracture",
            ),
            (
                "Our child is 11 and recovering from pneumonia.",
                "recovering from pneumonia",
            ),
            (
                "She’s recently been discharged following a stroke.",
                "discharged following a stroke",
            ),
            (
                "He fractured his left wrist last week.",
                "fractured his left wrist",
            ),
            (
                "We paid for physiotherapy following her back injury.",
                "physiotherapy following her back injury",
            ),
            ("Her dental implants cost £750.", "dental implants"),
            (
                "I need my eczema ointment delivered today.",
                "eczema ointment",
            ),
            (
                "My missed chemotherapy session was expensive.",
                "missed chemotherapy session",
            ),
            (
                "Her depression counselling appointment is today.",
                "depression counselling appointment",
            ),
            ("The walking frame cost him £85.", "walking frame"),
            (
                "She's expecting a baby in July 2028 and feels well.",
                "expecting a baby in July 2028",
            ),
        ] {
            let mut values = Vec::new();
            super::scan(text, &mut |a, b, _| values.push(&text[a..b]));
            assert_eq!(values, [expected], "{text}");
        }
    }

    #[test]
    fn general_health_information_and_unrelated_verbs_stay_visible() {
        for text in [
            "The course covers the diagnosis of bipolar disorder.",
            "I am taking notes for Monday.",
            "The dialysis centre is open on Tuesday evenings.",
            "My dialysis training is on Wednesday.",
            "She is recovering from a failed installation.",
            "The booklet covers physiotherapy after a hip fracture.",
            "My asthma cream study starts in June.",
            "The brochure explains how to get discharged after surgery.",
            "She fractured the ice with her walking frame.",
            "My dental implant training course is in August.",
            "The hearing aids cost £850 at the shop.",
            "My appointment is on Friday morning.",
            "The receptionist put me on hold for ten minutes.",
            "The team switched me to a new laundry service.",
            "I have diabetes research papers in the office.",
            "We suffer from insufficient bandwidth.",
            "My diabetes awareness fundraiser reached its goal.",
            "The leaflet explains how to report a severe nut allergy.",
            "The teacher explains pregnancy and allergic reactions.",
            "My allergy research paper was published today.",
            "The sample HbA1c reading was 41 mmol/mol.",
            "My reading was 20/25 in the exam.",
            "The sample reading was 106/66 mmHg.",
            "Her oncology textbook was revised.",
            "The charity runs an assistance dog scheme.",
            "She went for a blood test training course.",
            "I'm receiving chemotherapy training this term.",
            "My dyslexia workshop was cancelled.",
            "My cholesterol report covers 3 months.",
            "They put me on the waiting list for a boiler replacement.",
            "She is booked for a lecture on cataract surgery.",
            "The blood pressure illustration shows 120/80.",
            "My BP monitor instruction sheet includes the example 120/80.",
            "She has type 2 diabetes educational materials.",
            "She takes the bus to work.",
            "My diagnosis is still pending.",
            "His diagnosis is confidential.",
            "He was prescribed a course of exercise.",
            "We discussed treatment for panic attacks.",
            "Sertraline and insulin appear on the inventory.",
            "The technician diagnosed the laptop with a bad cable.",
            "I am on leave for three weeks.",
            "He started taking classes for work.",
        ] {
            super::scan(text, &mut |_, _, _| panic!("masked {text}"));
        }
    }
}
