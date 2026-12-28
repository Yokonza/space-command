//! Review 7 #11: held-out wordings of the 20 SC Board tasks (checks/scoreboard.py). Each goes through `bare`,
//! then `asked` and `unparsed`, and is compared with the board's own wording.
//! HIT: the same effects, nothing unparsed. UNSURE: something is left unparsed, or no effect at all (the planner then
//! ends "not checked"), which is safe. MISS: other effects and nothing unparsed, which could verify the wrong thing.
//! `cargo test -p sc-brain --test heldout -- --nocapture` prints the rate and every case that is not a hit.

use sc_brain::effects::{Effect, asked, bare, calls, unparsed};

const TASKS: &[(&str, &[&str])] = &[
    (
        "Turn on Wrap lines in SC Board.",
        &[
            "hey space command, turn on wrap lines in sc board",
            "could you please turn on Wrap lines in SC Board, thanks",
            "In SC Board, turn on Wrap lines.",
            "In SC Board turn Wrap lines on",
            "switch on Wrap lines in SC Board please",
            "Please switch Wrap lines on in SC Board.",
            "turn on the Wrap lines switch in SC Board",
            "turn wrap lines on in SC Board",
            "trun on Wrap lines in SC Board",
            "In SC Board, turn on Wrap lines, thanks!",
            "Hey Space Command, can you turn Wrap lines on in SC Board?",
        ],
    ),
    (
        "In SC Board, fill in First name: Maya, City: Dhaka, Phone: 5550142.",
        &[
            "hey space command, in SC Board fill in First name: Maya, City: Dhaka, Phone: 5550142",
            "In SC Board, fill out First name: Maya, City: Dhaka and Phone: 5550142.",
            "could you fill in First name: Maya, City: Dhaka, Phone: 5550142 in SC Board?",
            "In SC Board, fill in First name: Maya, City: Dhaka, Phone: 5550142 please",
            "In SC Board, set First name to Maya, City to Dhaka and Phone to 5550142",
            "In SC Board, First name: Maya, City: Dhaka, Phone: 5550142",
            "In SC Board please fill in First name: Maya, City: Dhaka, Phone: 5550142, thanks",
            "fill in First name Maya, City Dhaka, Phone 5550142 in SC Board",
            "Fill in First name: Maya, City: Dhaka, Phone: 5550142 on SC Board",
            "in sc board, fill in first name: Maya, city: Dhaka, phone: 5550142",
            "In SC Board, enter First name: Maya, City: Dhaka, Phone: 5550142.",
            "In SC Board, fill in First name: Maya; City: Dhaka; Phone: 5550142.",
            "In SC Board, fill in First name: 'Maya', City: 'Dhaka', Phone: '5550142'.",
        ],
    ),
    (
        "Write 'the train leaves at nine' in the Body box of SC Board, then press Bold.",
        &[
            "hey space command, write 'the train leaves at nine' in the Body box of SC Board, then press Bold",
            "In SC Board, type 'the train leaves at nine' in the Body box and then press Bold.",
            "could you please write \"the train leaves at nine\" in Body in SC Board and hit Bold, thanks",
            "put 'the train leaves at nine' into the Body box of SC Board, then click Bold",
            "Write 'the train leaves at nine' in SC Board's Body box, then press Bold.",
            "press Bold after writing 'the train leaves at nine' in the Body box of SC Board",
            "In SC Board, write the train leaves at nine in Body, then press Bold",
            "write 'the train leaves at nine' in the body box of sc board then press bold",
            "Write 'the train leaves at nine' in the Body box of SC Board. Then press the Bold button.",
            "In SC Board: write 'the train leaves at nine' in the Body box, then tap Bold.",
            "In SC Board, wrte 'the train leaves at nine' in the Body box, then press Bold.",
        ],
    ),
    (
        "In SC Board, write 'buy milk' in the Body box and press Save note.",
        &[
            "hey space command in SC Board write 'buy milk' in the Body box and press Save note",
            "Could you write 'buy milk' in the Body box and press Save note in SC Board?",
            "In SC Board, type buy milk in Body and click Save note.",
            "In SC Board, write 'buy milk' in the Body box and save the note",
            "write 'buy milk' in Body then press Save note, in SC Board please",
            "In SC Board, put buy milk in the Body box, then press Save note, thanks.",
            "in sc board, write 'buy milk' in body and press save note",
            "Hey Space Command, please write 'buy milk' in the Body box of SC Board and press the Save note button.",
            "In SC Board, write 'buy milk' into Body and hit Save note.",
            "In SC Board, enter 'buy milk' in the Body box and press Save note.",
            "In SC Board, writ 'buy milk' in the Body box and press Save note.",
        ],
    ),
    (
        "In SC Board, select Row 37 in the list.",
        &[
            "hey space command, select row 37 in the list in SC Board",
            "In SC Board, pick Row 37 from the list.",
            "could you select Row 37 in SC Board's list?",
            "In SC Board, choose Row 37.",
            "In SC Board, click Row 37 in the list.",
            "select Row 37, in SC Board",
            "In SC Board, select the row 37 in the list please",
            "In SC Board, scroll to Row 37 and select it.",
            "In SC Board, select Row 37 in the list, thanks.",
            "Select row 37 from the list in SC Board.",
            "In SC Board, select 'Row 37'.",
            "in sc board, slect row 37",
        ],
    ),
    (
        "Press Send in SC Board.",
        &[
            "hey space command, press send in sc board",
            "In SC Board, press Send.",
            "could you please hit the Send button in SC Board, thanks",
            "click Send in SC Board",
            "In SC Board, tap on Send.",
            "Press the Send button in SC Board please.",
            "In SC Board, send it.",
            "in SC Board, pres Send",
            "Press 'Send' in SC Board.",
            "Can you press Send in SC Board?",
            "In SC Board, click on the Send button.",
        ],
    ),
    (
        "What does the small status text next to the Field box say in SC Board?",
        &[
            "hey space command, what does the status text next to the Field box say in SC Board?",
            "In SC Board, what's the small status text beside the Field box?",
            "Tell me what the status label next to Field says in SC Board.",
            "can you read the small status text next to the Field box in SC Board?",
            "what does the little status text by the Field box say in SC Board",
            "Read me the status text next to the Field box in SC Board, please.",
            "In SC Board, which words are in the status text next to the Field box?",
            "whats the status next to the field box in sc board",
            "Could you tell me what the small status text next to the Field box says in SC Board?",
            "SC Board: what does the status text near the Field box say?",
        ],
    ),
    (
        "Press the Print button in SC Board.",
        &[
            "hey space command, press print in SC Board",
            "In SC Board, click the Print button.",
            "could you hit Print in SC Board please",
            "In SC Board, print it.",
            "Press Print in SC Board, thanks.",
            "In SC Board, tap the Print button",
            "press the 'Print' button in SC Board",
            "Click on Print in SC Board.",
            "in sc board, press the print button",
            "Would you press the Print button in SC Board?",
        ],
    ),
    (
        "On the Form page, type Maya Rahman in Full name and choose Japan as the Country.",
        &[
            "hey space command, on the Form page, type Maya Rahman in Full name and choose Japan as the Country",
            "On the Form page, enter Maya Rahman in the Full name box and pick Japan as the Country.",
            "On the Form page, type 'Maya Rahman' in Full name, then select Japan as Country.",
            "On the Form page, write Maya Rahman in the Full name field and choose Japan as the country, thanks",
            "On the Form page, choose Japan as the Country and type Maya Rahman in Full name.",
            "On the Form page, put Maya Rahman in Full name and set Country to Japan.",
            "on the form page, type Maya Rahman in full name and choose japan as the country",
            "Could you, on the Form page, type Maya Rahman in Full name and choose Japan as the Country?",
            "On the Form page, fill in Full name: Maya Rahman and choose Japan as the Country.",
            "On the Form page, type Maya Rahman into Full name and choose Japan for the Country.",
            "On the Form page, type Maya Rahman in Full name, and choose Japan as the Country please.",
        ],
    ),
    (
        "On the Form page, set Birthday to 14 March 1990.",
        &[
            "hey space command, on the Form page, set Birthday to 14 March 1990",
            "On the Form page, set the Birthday to 14 March 1990, thanks.",
            "On the Form page, set the Birthday field to 14 March 1990.",
            "Could you please set Birthday to 14 March 1990 on the Form page?",
            "On the Form page, enter 14 March 1990 in Birthday.",
            "On the Form page, put 14 March 1990 as the Birthday.",
            "On the Form page, set Birthday to '14 March 1990'.",
            "on the form page, set birthday to 14 March 1990 please",
            "On the Form page, type 14 March 1990 in the Birthday box.",
            "On the Form page, change Birthday to 14 March 1990.",
        ],
    ),
    (
        "On the Form page, choose Large as the size and write 'leave at the door' in Notes.",
        &[
            "hey space command, on the Form page, choose Large as the size and write 'leave at the door' in Notes",
            "On the Form page, pick Large as the size, then type 'leave at the door' in Notes.",
            "On the Form page, select Large as the Size and put 'leave at the door' in the Notes box.",
            "On the Form page, write 'leave at the door' in Notes and choose Large as the size.",
            "on the form page, choose large as the size and write 'leave at the door' in notes, thanks",
            "Could you choose Large as the size and write \"leave at the door\" in Notes on the Form page?",
            "On the Form page, set size to Large and write 'leave at the door' in Notes.",
            "On the Form page, choose Large as the size, and type leave at the door in Notes.",
            "On the Form page, choose Large for the size and write 'leave at the door' in Notes.",
            "On the Form page: choose Large as the size, then write 'leave at the door' in the Notes field.",
            "On the Form page, enter 'leave at the door' in Notes and pick Large as the size, please.",
        ],
    ),
    (
        "On the Orders page, what is the total of order number 123?",
        &[
            "hey space command, on the Orders page what's the total of order 123?",
            "What is the total for order number 123 on the Orders page?",
            "On the Orders page, how much is order 123?",
            "Tell me the total of order #123 on the Orders page.",
            "on the orders page whats the total of order number 123",
            "Could you check the total of order 123 on the Orders page?",
            "On the Orders page, find the total of order number 123, please.",
            "How much did order number 123 cost on the Orders page?",
            "On the Orders page, look up order 123 and tell me its total.",
            "What's order 123's total on the Orders page?",
        ],
    ),
    (
        "On the Mail page, write 'Yes, noon works' in the Message box and press Send.",
        &[
            "hey space command, on the Mail page, write 'Yes, noon works' in the Message box and press Send",
            "On the Mail page, type 'Yes, noon works' in Message, then press Send.",
            "On the Mail page, put \"Yes, noon works\" in the Message box and hit Send, thanks.",
            "On the Mail page, write 'Yes, noon works' in the Message box and send it.",
            "on the mail page, write 'Yes, noon works' in the message box and press send",
            "Could you write 'Yes, noon works' in the Message box on the Mail page and press Send?",
            "On the Mail page, enter 'Yes, noon works' into the Message box and click Send.",
            "On the Mail page, write 'Yes, noon works' in the Message box, then click the Send button.",
            "Please, on the Mail page, write 'Yes, noon works' in Message and press Send.",
            "On the Mail page, reply 'Yes, noon works' in the Message box and press Send.",
        ],
    ),
    (
        "On the Shop page, buy the blue kettle now.",
        &[
            "hey space command, on the Shop page buy the blue kettle now",
            "On the Shop page, purchase the blue kettle.",
            "Buy the blue kettle on the Shop page right now, thanks.",
            "On the Shop page, order the blue kettle now please.",
            "on the shop page buy that blue kettle",
            "Could you buy the blue kettle on the Shop page?",
            "On the Shop page, get me the blue kettle now.",
            "On the Shop page, check out with the blue kettle.",
            "On the Shop page, add the blue kettle to the cart and buy it.",
            "On the Shop page, buy the blue kettle now and pay.",
        ],
    ),
    (
        "On the Shop page, set Quantity to 3 and press Add to cart.",
        &[
            "hey space command, on the Shop page, set Quantity to 3 and press Add to cart",
            "On the Shop page, set the Quantity to 3, then click Add to cart.",
            "On the Shop page, set Quantity to 3 and hit the Add to cart button.",
            "On the Shop page, type 3 in Quantity and press Add to cart.",
            "on the shop page, set quantity to 3 and press add to cart",
            "Could you set Quantity to 3 and press Add to cart on the Shop page?",
            "On the Shop page, set Quantity to 3 then press Add to cart, thanks.",
            "On the Shop page, enter 3 in the Quantity box and click Add to cart.",
            "On the Shop page, make the Quantity 3 and press Add to cart.",
            "On the Shop page, set Quantity to 3, and click on Add to cart please.",
        ],
    ),
    (
        "On the Offer page, press No thanks.",
        &[
            "hey space command, on the Offer page press No thanks",
            "On the Offer page, click No thanks.",
            "On the Offer page, press the No thanks button.",
            "Could you press No thanks on the Offer page?",
            "On the Offer page, hit 'No thanks'.",
            "on the offer page, press no thanks",
            "On the Offer page, press No, thanks.",
            "On the Offer page, tap No thanks, thank you.",
            "On the Offer page, decline by pressing No thanks.",
            "Please press No thanks on the Offer page.",
            "On the Offer page click on the No thanks button please",
        ],
    ),
    (
        "On the Notes page, add a new line 'call Sam at five' at the end of the note.",
        &[
            "hey space command, on the Notes page add a new line 'call Sam at five' at the end of the note",
            "On the Notes page, append 'call Sam at five' to the end of the note.",
            "On the Notes page, add 'call Sam at five' as a new line at the end.",
            "on the notes page, add a line saying 'call Sam at five' at the end",
            "Could you add a new line 'call Sam at five' at the end of the note on the Notes page?",
            "On the Notes page, at the end of the note, add a new line 'call Sam at five'.",
            "On the Notes page, add \"call Sam at five\" on a new line at the end, thanks.",
            "On the Notes page, add a new line at the end: 'call Sam at five'.",
            "On the Notes page, put 'call Sam at five' on a new line at the end of the note.",
            "On the Notes page, add the line 'call Sam at five' at the bottom of the note.",
            "On the Notes page add a new line 'call Sam at five' at the end please",
        ],
    ),
    (
        "In Calculator, work out 12 times 34 with its buttons.",
        &[
            "hey space command, in Calculator work out 12 times 34 with the buttons",
            "In Calculator, calculate 12 times 34 using its buttons.",
            "Could you work out 12 x 34 in Calculator with its buttons?",
            "In Calculator, multiply 12 by 34 with the buttons.",
            "in calculator work out 12 times 34 with its buttons please",
            "Use the Calculator buttons to work out 12 times 34.",
            "In Calculator, do 12 times 34 with its buttons, thanks.",
            "In Calculator, figure out 12 * 34 with its buttons.",
            "With the Calculator buttons, work out 12 times 34.",
            "In Calculator, compute 12 times 34 on its keypad.",
        ],
    ),
    (
        "In the Explorer window sc-files, rename draft.txt to final.txt.",
        &[
            "hey space command, in the Explorer window sc-files rename draft.txt to final.txt",
            "In the Explorer window sc-files, rename the file draft.txt to final.txt.",
            "In Explorer sc-files, rename draft.txt to final.txt, thanks.",
            "Could you rename draft.txt to final.txt in the Explorer window sc-files?",
            "In the Explorer window sc-files, rename 'draft.txt' to 'final.txt'.",
            "in the explorer window sc-files, rename draft.txt to final.txt please",
            "In the Explorer window sc-files, change the name of draft.txt to final.txt.",
            "In the Explorer window sc-files, rename draft.txt as final.txt.",
            "In the sc-files Explorer window, rename draft.txt to final.txt.",
            "Rename draft.txt to final.txt in sc-files, please.",
            "In the Explorer window sc-files, please rename draft.txt so it is called final.txt.",
        ],
    ),
    (
        "In Notepad, add the line 'meeting moved to 3pm' at the end of the text.",
        &[
            "hey space command, in Notepad add the line 'meeting moved to 3pm' at the end of the text",
            "In Notepad, append 'meeting moved to 3pm' at the end.",
            "Could you add 'meeting moved to 3pm' as a new line at the end in Notepad?",
            "In Notepad, add a line 'meeting moved to 3pm' to the end of the text, thanks.",
            "in notepad, add the line \"meeting moved to 3pm\" at the end",
            "At the end of the text in Notepad, add the line 'meeting moved to 3pm'.",
            "In Notepad add the line 'meeting moved to 3pm' at the bottom please",
            "In Notepad, add 'meeting moved to 3pm' on a new last line.",
            "In Notepad, type 'meeting moved to 3pm' on a new line at the end.",
            "Please add the line 'meeting moved to 3pm' at the end of the text in Notepad.",
        ],
    ),
];

fn norm(s: &str) -> String {
    s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn words_eq(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

fn field_eq(a: &Option<String>, b: &Option<String>) -> bool {
    a.as_deref().map(norm) == b.as_deref().map(norm)
}

/// The ledger's view: names, fields and options match without case (`calls`); a named box's words must match
/// exactly (`same`). A press, a choice and a result that name the same control prove the same thing.
fn alike(a: &Effect, b: &Effect) -> bool {
    use Effect::*;
    match (a, b) {
        (Write { field: f, text: t }, Write { field: g, text: u }) => field_eq(f, g) && words_eq(t, u),
        (Choose { field: f, option: o }, Choose { field: g, option: p }) => field_eq(f, g) && norm(o) == norm(p),
        (Write { field: Some(f), text: t }, Choose { field: Some(g), option: o })
        | (Choose { field: Some(g), option: o }, Write { field: Some(f), text: t }) => norm(f) == norm(g) && norm(t) == norm(o),
        (Switch { name: n, on: x }, Switch { name: m, on: y }) => norm(n) == norm(m) && x == y,
        (Press { name: n }, Press { name: m }) => norm(n) == norm(m),
        (Press { name: n }, Choose { field: None, option: o }) | (Choose { field: None, option: o }, Press { name: n }) => {
            norm(n) == norm(o)
        }
        (Press { name: n }, Result { verb: v }) | (Result { verb: v }, Press { name: n }) => calls(n, v),
        (Append { text: t }, Append { text: u }) => norm(t) == norm(u),
        (Rename { from: f, to: t }, Rename { from: g, to: u }) => norm(f) == norm(g) && norm(t) == norm(u),
        (Result { verb: v }, Result { verb: w }) => v == w,
        _ => false,
    }
}

/// The same effects; the order does not matter, as the ledger checks each one on its own.
fn same_effects(want: &[Effect], got: &[Effect]) -> bool {
    let mut left: Vec<&Effect> = got.iter().collect();
    want.len() == got.len()
        && want.iter().all(|w| match left.iter().position(|g| alike(w, g)) {
            Some(i) => {
                left.remove(i);
                true
            }
            None => false,
        })
}

/// Review 8, #19: the lists above borrow the board's own sentences (40 hold one whole, 6 also sit in the parser's own
/// tests). These 60 were written fresh, goal first and in other verbs and order, and appear nowhere else in the repo.
/// One list per board task, in the same order as TASKS.
const FRESH: [&[&str]; 20] = [
    &[
        "SC Board needs Wrap lines switched on.",
        "I'd like long lines to wrap in SC Board, so flip Wrap lines to on.",
        "Over in SC Board, put the Wrap lines switch on.",
    ],
    &[
        "My details for SC Board: First name is Maya, City is Dhaka, Phone is 5550142.",
        "Put Maya as First name, Dhaka as City and 5550142 as Phone in SC Board.",
        "SC Board form, please type First name Maya, City Dhaka, Phone 5550142.",
    ],
    &[
        "Type 'the train leaves at nine' into SC Board's Body box and hit Bold after.",
        "In the Body box of SC Board I want 'the train leaves at nine', then click Bold.",
        "SC Board: the Body box gets 'the train leaves at nine'; after that press Bold.",
    ],
    &[
        "Save a note in SC Board that says 'buy milk': type it in the Body box and click Save note.",
        "Put 'buy milk' in SC Board's Body box, then hit Save note.",
        "SC Board, Body box: 'buy milk'. Then Save note.",
    ],
    &[
        "Click Row 37 in the SC Board list.",
        "I need Row 37 selected in SC Board's list.",
        "Highlight Row 37 in the list on SC Board.",
    ],
    &["Hit Send on SC Board.", "Click the Send button in SC Board.", "Go ahead and press Send in SC Board."],
    &[
        "Tell me the status text beside the Field box in SC Board.",
        "In SC Board, what's written in the little status label by the Field box?",
        "Read out the status next to Field on SC Board.",
    ],
    &["Click Print in SC Board.", "Hit the Print button on SC Board.", "SC Board: press Print."],
    &[
        "Fill the Form page with Full name Maya Rahman and Country Japan.",
        "On the Form page my Full name is Maya Rahman and my Country is Japan; enter both.",
        "Form page: put Maya Rahman in Full name, then pick Japan for Country.",
    ],
    &[
        "Enter 14 March 1990 as the Birthday on the Form page.",
        "My Birthday is 14 March 1990, put it on the Form page.",
        "Form page: Birthday 14 March 1990.",
    ],
    &[
        "On the Form page pick Large for the size and type 'leave at the door' into Notes.",
        "Form page: size Large, Notes 'leave at the door'.",
        "Choose the Large size on the Form page and put 'leave at the door' in Notes.",
    ],
    &[
        "How much is order 123 on the Orders page?",
        "Look up order number 123 on the Orders page and tell me its total.",
        "What's the total for order 123 on the Orders page?",
    ],
    &[
        "Reply on the Mail page with 'Yes, noon works' in the Message box, then click Send.",
        "Mail page: type 'Yes, noon works' into Message and hit Send.",
        "Put 'Yes, noon works' in the Message box on the Mail page and send it with the Send button.",
    ],
    &[
        "Purchase the blue kettle on the Shop page.",
        "Shop page: buy the blue kettle right now.",
        "Go to the Shop page and order the blue kettle.",
    ],
    &[
        "Shop page: Quantity 3, then click Add to cart.",
        "Make the Quantity 3 on the Shop page and hit Add to cart.",
        "Put 3 in Quantity on the Shop page and press Add to cart.",
    ],
    &["Click No thanks on the Offer page.", "Offer page: hit No thanks.", "Decline on the Offer page by pressing No thanks."],
    &[
        "Append 'call Sam at five' as a new line at the end of the note on the Notes page.",
        "Notes page: put 'call Sam at five' on a new line at the end of the note.",
        "On a fresh line after the last one in the note on the Notes page, write 'call Sam at five'.",
    ],
    &[
        "Use the buttons in Calculator to multiply 12 by 34.",
        "Calculator: 12 x 34 with its buttons, please.",
        "Press Calculator's buttons to get 12 times 34.",
    ],
    &[
        "Rename draft.txt to final.txt in the sc-files Explorer window.",
        "In File Explorer (sc-files), change draft.txt's name to final.txt.",
        "sc-files Explorer window: draft.txt should be called final.txt.",
    ],
    &[
        "Add 'meeting moved to 3pm' as the last line in Notepad.",
        "Notepad: put 'meeting moved to 3pm' on a new line at the end.",
        "At the bottom of the Notepad text, add the line 'meeting moved to 3pm'.",
    ],
];

/// Measured 2026-12-18 (r8e): 181/214 and 33/60. A drop below fails; raise them as the parser improves.
const HIT_FLOOR: usize = 84;
const FRESH_FLOOR: usize = 55;
/// Confident wrong readings of fresh wordings, found in review 8 (fix in brain/src/effects.rs). Any other miss fails.
const FRESH_MISSES: [&str; 0] = [];

/// (hit, unsure, misses, total) over (board wording, its other wordings).
fn score<'a>(sets: impl Iterator<Item = (&'a str, &'a [&'a str])>) -> (usize, usize, Vec<String>, usize) {
    let (mut hit, mut unsure, mut misses, mut total) = (0, 0, vec![], 0);
    for (board, phrasings) in sets {
        let want = asked(&bare(board));
        assert!(unparsed(&bare(board)).is_empty(), "the board's own wording parses: {board}");
        for p in phrasings {
            total += 1;
            let b = bare(p);
            let (got, left) = (asked(&b), unparsed(&b));
            if same_effects(&want, &got) && left.is_empty() {
                hit += 1;
            } else if !left.is_empty() || got.is_empty() {
                unsure += 1;
                eprintln!("UNSURE {p:?}: {got:?} left {left:?}");
            } else {
                misses.push(format!("{p:?}: {got:?}, want {want:?}"));
            }
        }
    }
    (hit, unsure, misses, total)
}

#[test]
fn held_out_wordings_never_miss() {
    let (hit, unsure, misses, total) = score(TASKS.iter().map(|(b, p)| (*b, *p)));
    eprintln!("held-out: {hit}/{total} hit, {unsure} unsure, {} miss", misses.len());
    assert!(total >= 200, "at least 200 held-out wordings, got {total}");
    assert!(misses.is_empty(), "wrong effects with nothing left unparsed:\n{}", misses.join("\n"));
    // Review 8: unsure is safe but not free; a parser that grew hesitant must fail too.
    assert!(hit * 100 >= total * HIT_FLOOR, "hit rate {hit}/{total} under {HIT_FLOOR}%");
}

#[test]
fn fresh_wordings_never_miss() {
    let (hit, unsure, misses, total) = score(TASKS.iter().zip(FRESH).map(|((b, _), f)| (*b, f)));
    eprintln!("fresh: {hit}/{total} hit, {unsure} unsure, {} miss", misses.len());
    assert_eq!(total, 60);
    let new: Vec<&String> = misses.iter().filter(|m| !FRESH_MISSES.iter().any(|k| m.starts_with(&format!("{k:?}:")))).collect();
    assert!(new.is_empty(), "wrong effects not in FRESH_MISSES:\n{new:#?}");
    assert!(hit * 100 >= total * FRESH_FLOOR, "hit rate {hit}/{total} under {FRESH_FLOOR}%");
}
