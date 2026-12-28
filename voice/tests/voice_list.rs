//! r32c: Windows' voice list read from 8 threads at once, 50 times, with no thread holding COM in between, as
//! tests and the app's tokio workers do. Each wave's threads end, so COM's shared apartment ended with them while the
//! `windows` crate kept the speech factory it made there: the next wave crashed the process (access violation).
//! It runs in its own process so a crash fails only this test.

#[cfg(windows)]
#[test]
fn the_voice_list_is_safe_from_eight_threads_at_once() {
    let read = || std::thread::spawn(sc_voice::speak::Windows::voices).join().unwrap();
    let first = read();
    for _ in 0..50 {
        let wave: Vec<_> = (0..8).map(|_| std::thread::spawn(sc_voice::speak::Windows::voices)).collect();
        for t in wave {
            assert_eq!(t.join().unwrap(), first, "the same list every time");
        }
    }
}
