//! sc-hands.exe. App starts it and writes the pipe name and the secret on standard input.
//! `sc-hands.exe --guard` is the key guard: if Hands dies, it lets go of a button Hands held.

fn main() {
    sc_hands::init();
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--guard") {
        sc_hands::input::guard();
        sc_hands::exit(0);
    }
    // Without the guard nothing that stays held is sent (review 2).
    if let Err(why) = std::env::current_exe().map_err(|e| e.to_string()).and_then(|me| sc_hands::input::start_guard(&me)) {
        eprintln!("{why}");
    }
    let code = match sc_hands::server::run() {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("{why}");
            1
        }
    };
    sc_hands::exit(code)
}
