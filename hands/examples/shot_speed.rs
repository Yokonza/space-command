//! Times 20 pictures each: primary monitor as JPEG 1440, and a 768x768 PNG crop. Prints only numbers.
use sc_core::protocol::Area;
use std::time::Instant;

fn main() {
    sc_hands::init();
    let rect = sc_hands::shot::area_rect(&Area::Screen { monitor: 0 }).unwrap();
    println!("monitor {}x{}", rect[2] - rect[0], rect[3] - rect[1]);
    let crop = [rect[0], rect[1], rect[0] + 768, rect[1] + 768];
    for (name, r, max, png) in [("jpeg 1440", rect, 1440, false), ("png 768x768", crop, 0, true)] {
        let mut ms: Vec<f64> = (0..20)
            .map(|_| {
                let t = Instant::now();
                std::hint::black_box(sc_hands::shot::take(r, max, png, &[]).unwrap());
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        println!("{name}: median {:.1} ms, worst {:.1} ms", ms[10], ms[19]);
    }
}
