// trace generator: same CLI shape as the oracle probe (dev helper).
use pultorak_rs::runner::{run_trace, Event, Images, Kind};
use std::path::PathBuf;

fn main() {
    let mut cycles = 200i64;
    let mut events = Vec::new();
    let mut fix = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut i = 1;
    while i < std::env::args().len() {
        let a = std::env::args().nth(i).unwrap();
        if let Some(v) = a.strip_prefix("--cycles=") {
            cycles = v.parse().unwrap();
        } else if let Some(v) = a.strip_prefix("--fixtures=") {
            fix = PathBuf::from(v);
        } else if let Some(v) = a.strip_prefix("--purst0=") {
            events.push(Event { cyc: v.parse().unwrap(), kind: Kind::Purst0, code: 0 });
        } else if let Some(v) = a.strip_prefix("--run1=") {
            events.push(Event { cyc: v.parse().unwrap(), kind: Kind::Run1, code: 0 });
        } else if let Some(v) = a.strip_prefix("--step1=") {
            events.push(Event { cyc: v.parse().unwrap(), kind: Kind::Step1, code: 0 });
        } else if let Some(v) = a.strip_prefix("--key=") {
            let (c, k) = v.split_once(':').unwrap();
            events.push(Event {
                cyc: c.parse().unwrap(),
                kind: Kind::Key,
                code: u32::from_str_radix(k, 8).unwrap(),
            });
        }
        i += 1;
    }
    let n = |s: &str| std::fs::read(fix.join(s)).unwrap();
    let cpm: [Vec<u8>; 7] = [
        n("CPM1_8.hex"),
        n("CPM9_16.hex"),
        n("CPM17_24.hex"),
        n("CPM25_32.hex"),
        n("CPM33_40.hex"),
        n("CPM41_48.hex"),
        n("CPM49_56.hex"),
    ];
    let h = n("agc_H.hex");
    let l = n("agc_L.hex");
    let images = Images { cpm: std::array::from_fn(|k| &cpm[k][..]), agc_h: &h, agc_l: &l };
    print!("{}", run_trace(&images, cycles, &events));
}
