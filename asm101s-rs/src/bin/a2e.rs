//! Byte-exact CLI mirror of `ASM101S/asciiToEbcdic.py` __main__.
//! Crash paths (IndexError / TypeError / ValueError) mirror as rc=1 after
//! flushing stdout (Python flushes its buffer on exit).
use asm101s_rs::ebcdic::{convert, Opts};
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut folder = "../EBCDIC".to_string();
    let mut remove = false;
    let mut target = "EBCDIC".to_string();
    let mut source = "ASCII".to_string();
    let legal = ["EBCDIC", "ASCII", "UTF-8"];
    let mut file: Option<String> = None;
    let mut columns: Option<usize> = None;

    let mut out: Vec<u8> = Vec::new();
    macro_rules! flush_die {
        () => {{
            write_all(&out);
            std::process::exit(1);
        }};
    }

    for parm in &args {
        if parm == "--" {
            break;
        } else if parm.starts_with("--folder=") {
            folder = parm["--folder=".len()..].to_string();
            if !folder.starts_with('/') && !folder.starts_with("../") {
                out.extend(b"Do not use a subfolder of the current working folder\n");
                flush_die!();
            }
        } else if parm == "--remove" {
            remove = true;
        } else if parm.starts_with("--target=") {
            target = parm["--target=".len()..].to_string();
            if !legal.contains(&target.as_str()) {
                out.extend(b"Not an allowed target\n");
                flush_die!();
            }
            folder = format!("../{}", target);
        } else if parm.starts_with("--source=") {
            source = parm["--source=".len()..].to_string();
            if !legal.contains(&source.as_str()) {
                out.extend(b"Not an allowed source\n");
                flush_die!();
            }
        } else if parm.starts_with("--file=") {
            file = Some(parm["--file=".len()..].to_string());
        } else if parm.starts_with("--columns=") {
            match parm["--columns=".len()..].trim().parse::<usize>() {
                Ok(v) => columns = Some(v),
                Err(_) => flush_die!(), // stock ValueError traceback
            }
        } else if parm == "--help" {
            for l in [
                "Recursively convert ASCII, UTF-8, or EBCDIC files with",
                "names of the form *.xpl, *.hal, or *.bal in the current",
                "folder to ASCII, UTF-8, or EBCDIC, storing them in a new",
                "folder.  Optionally remove \"modern\" program comments",
                "added by the Virtual AGC Project.",
                "",
                "IMPORTANT: These conversions are specific to character",
                "substitutions present in space-shuttle related software",
                "presented by the Virtual AGC Project.  *Not* suitable for",
                "general purposes!",
                "",
                "Usage:",
                "\tasciiToEbcdic [OPTIONS]",
                "",
                "The allowed [OPTIONS] are:",
                "    --source=T   (Default \"ASCII\".) Specify the encoding",
                "                 of the input file.  The choices are",
                "                 \"ASCII\", \"UTF-8\", or \"EBCDIC\".",
                "    --target=T   (Default \"EBCDIC\".) Specify the encoding",
                "                 of the otuput file.  The choices are",
                "                 \"ASCII\", \"UTF-8\", or \"EBCDIC\".",
                "    --folder=F   (Default is \"../\" plus the target output",
                "                 type. See --target.)  F is the pathname",
                "                 of the desired output folder.  Must start",
                "                 with either \"/\" or \"../\".",
                "                 NOTE: --target overrides this option, so",
                "                 make sure it *follows* --target on the",
                "                 command line.",
                "    --remove     Removes file headers added by the Virtual",
                "                 AGC Project.  By default, these kept.",
                "    --file=F     The requests conversion of a single file",
                "                 rather than an entire folder.  If the",
                "                 target encoding is ASCII or UTF-8, then",
                "                 output is to stdout.  Otherwise, the output",
                "                 is to a file of the same name, but",
                "                 suffixed by \".ebcdic\".",
                "    --columns=N  Inserts a newline after every Nth column.",
                "                 The default is to make no such insertions.",
                "                 Only for --target=ASCII.",
            ] {
                out.extend(l.as_bytes());
                out.push(b'\n');
            }
            write_all(&out);
            std::process::exit(0);
        } else {
            out.extend(b"Unrecognized command-line parameter.  Use --help for help.\n");
            flush_die!();
        }
    }

    let opts = Opts { source, target, remove, columns };

    if let Some(f) = file {
        // stock evaluates open(file+".ebcdic","wb") BEFORE convert(): the
        // file exists (empty) even on abort/crash paths.
        let ebc_target = opts.target == "EBCDIC";
        if ebc_target {
            let nfilename = format!("{}.ebcdic", f);
            if std::fs::File::create(&nfilename).is_err() {
                write_all(&out); // stock open() exception
                eprintln!("stock-mirror: uncaught exception (traceback elided)");
                std::process::exit(1);
            }
        }
        let raw = std::fs::read(&f);
        let res: Option<asm101s_rs::ebcdic::Outcome> = match raw {
            Ok(r) => Some(convert(&f, &r, &opts)),
            Err(_) => {
                out.extend(format!("Converting {}\n", f).as_bytes());
                out.extend(b"Could not read the file\n");
                None
            }
        };
        if let Some(o) = res {
            if o.aborted {
                // stock: aborted list exists but --file mode just exits 0
                // after convert() returns (the write target is closed).
                for l in &o.lines {
                    out.extend(l.as_bytes());
                    out.push(b'\n');
                }
                if o.crashed {
                    write_all(&out);
                    eprintln!("stock-mirror: uncaught exception (traceback elided)");
                    std::process::exit(1);
                }
                write_all(&out);
                return;
            }
            let to_stdout = opts.target != "EBCDIC";
            if to_stdout {
                out.extend(&o.bytes); // buffer.write lands before text
                for l in &o.lines {
                    out.extend(l.as_bytes());
                    out.push(b'\n');
                }
                write_all(&out);
            } else {
                for l in &o.lines {
                    out.extend(l.as_bytes());
                    out.push(b'\n');
                }
                let nfilename = format!("{}.ebcdic", f);
                if std::fs::File::options()
                    .write(true)
                    .truncate(true)
                    .open(&nfilename)
                    .and_then(|mut h| h.write_all(&o.bytes))
                    .is_err()
                {
                    out.extend(b"Failed to write output file\n");
                }
                write_all(&out);
            }
        } else {
            write_all(&out);
        }
        return;
    }

    // Folder mode.  Stock glob('**/*.xpl', recursive=True) yields entries in
    // raw scandir (getdents) order, which is machine/FS dependent (name-hash
    // or creation order).  We process in sorted path order instead so the
    // report is deterministic on every filesystem; goldens are regenerated
    // in that same order (oracle/gen_goldens.py canonicalizes folder-mode
    // stdout the same way).
    if std::fs::create_dir(&folder).is_err() {
        out.extend(format!("The output folder {} already exists. Remove it first.\n", folder).as_bytes());
        out.extend(b"Aborting ...\n");
        write_all(&out);
        std::process::exit(1);
    }
    let mut aborted: Vec<String> = Vec::new();
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    collect_walk(&std::path::Path::new("."), &mut files);
    files.sort();
    for ext in ["xpl", "hal", "bal"] {
        for path in &files {
            if path.extension().and_then(|e| e.to_str()) != Some(ext) {
                continue;
            }
            let rel = path.strip_prefix(".").unwrap().to_string_lossy().to_string();
            let rel = rel.trim_start_matches('/').to_string();
            let raw = std::fs::read(path);
            match raw {
                Ok(r) => {
                    let o = convert(&rel, &r, &opts);
                    for l in &o.lines {
                        out.extend(l.as_bytes());
                        out.push(b'\n');
                    }
                    if o.aborted {
                        if o.crashed {
                            write_all(&out);
                            eprintln!("stock-mirror: uncaught exception (traceback elided)");
                            std::process::exit(1);
                        }
                        aborted.push(rel);
                        continue;
                    }
                    let nfilename = format!("{}/{}", folder, rel);
                    if let Some(dir) = std::path::Path::new(&nfilename).parent() {
                        std::fs::create_dir_all(dir).ok();
                    }
                    if std::fs::File::create(&nfilename)
                        .and_then(|mut h| h.write_all(&o.bytes))
                        .is_err()
                    {
                        out.extend(b"Failed to write output file\n");
                        aborted.push(rel);
                    }
                }
                Err(_) => {
                    out.extend(format!("Converting {}\n", rel).as_bytes());
                    out.extend(b"Could not read the file\n");
                    aborted.push(rel);
                }
            }
        }
    }
    if aborted.is_empty() {
        out.extend(b"Success!\n");
    } else {
        out.extend(b"The following files failed and were aborted:\n");
        for f in aborted {
            out.extend(format!("\t{}\n", f).as_bytes());
        }
    }
    write_all(&out);
}

fn write_all(b: &[u8]) {
    let so = std::io::stdout();
    let mut lock = so.lock();
    lock.write_all(b).ok();
    lock.flush().ok();
}

fn collect_walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let entries: Vec<_> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.flatten().collect(),
        Err(_) => return,
    };
    // Raw walk; caller sorts (deterministic order across filesystems).
    for e in entries {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name == "." || name == ".." {
            continue;
        }
        if p.is_dir() {
            collect_walk(&p, out);
        } else {
            out.push(p);
        }
    }
}
