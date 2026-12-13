//! Diff probe: word-level diff with operator provenance (dev tool).
use yayul_rs::AsmResult;

fn main() {
    let root = std::env::args().nth(1).unwrap_or_else(|| {
        "/home/erik/workspace/agc-tools-virtualagc".to_string()
    });
    let which = std::env::args().nth(2).unwrap_or_else(|| "L116".to_string());
    let (rom, main_agc) = match which.as_str() {
        "L116" => ("LUMINARY116.ROM", "Luminary116/MAIN.agc"),
        "C055" => ("COMANCHE055.ROM", "Comanche055/MAIN.agc"),
        _ => ("LUMINARY099.ROM", "Luminary099/MAIN.agc"),
    };
    let rom = std::fs::read(format!(
        "{}/../ragc-ropes/res/{rom}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let a: AsmResult = yayul_rs::assemble(std::path::Path::new(&root).join(main_agc).as_path())
        .unwrap();
    let img = a.bin_image();
    let mut trace = std::collections::HashMap::new();
    for (b, s, op) in a.wtrace {
        trace.insert((b, s), op);
    }
    let mut hist: std::collections::HashMap<String, usize> = Default::default();
    let mut shown = 0;
    for i in (0..img.len()).step_by(2) {
        let want = ((rom[i] as u16) << 8 | rom[i + 1] as u16) >> 1;
        let got = ((img[i] as u16) << 8 | img[i + 1] as u16) >> 1;
        if want != got {
            let slot = i / 2 / 1024;
            let off = i / 2 % 1024;
            let bank = yayul_rs::bank_of_bin_slot(slot);
            let op = trace
                .get(&(bank, off))
                .cloned()
                .unwrap_or_else(|| "<none>".to_string());
            *hist.entry(op.clone()).or_default() += 1;
            if shown < 60 {
                println!(
                    "slot{slot:#04o} bank{bank:#04o} off{off:#06o} want {want:#07o} got {got:#07o} xor {:#07o} [{op}]",
                    want ^ got
                );
                shown += 1;
            }
        }
    }
    let mut h: Vec<_> = hist.into_iter().collect();
    h.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!("--- operator histogram of diffs (top 30) ---");
    for (op, n) in h.iter().take(30) {
        println!("{n:5} {op}");
    }
    println!("total diffs ops={}", h.len());
}
