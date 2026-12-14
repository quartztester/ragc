//! I/O host line reader — port of iohost.c/h. HalUCP/Options wiring is
//! out-of-tier; the port keeps the line-split semantics (JS-style split on
//! '\n', drop one trailing empty line, CRLF strip), the verbose
//! "input exhausted" message, and handle_output's stdout fallback.

pub const IOHOST_MAX_CHANNEL: usize = 8;

pub struct IOHost {
    pub in_files: [Option<String>; IOHOST_MAX_CHANNEL],
    pub verbose: bool,
    in_lines: Vec<Vec<String>>,
    in_next: Vec<usize>,
    in_configured: Vec<bool>,
}

impl Default for IOHost {
    fn default() -> Self {
        IOHost {
            in_files: Default::default(),
            verbose: false,
            in_lines: vec![Vec::new(); IOHOST_MAX_CHANNEL],
            in_next: vec![0; IOHOST_MAX_CHANNEL],
            in_configured: vec![false; IOHOST_MAX_CHANNEL],
        }
    }
}

fn load_input_file(content: &[u8]) -> Vec<String> {
    // split on '\n' over indices 0..=len (JS content.split('\n'))
    let mut lines: Vec<String> = Vec::new();
    let mut start = 0usize;
    for i in 0..=content.len() {
        if i == content.len() || content[i] == b'\n' {
            let mut line_len = i - start;
            if line_len > 0 && content[start + line_len - 1] == b'\r' {
                line_len -= 1; // CRLF-terminated source
            }
            lines.push(String::from_utf8_lossy(&content[start..start + line_len]).into_owned());
            start = i + 1;
        }
    }
    if lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        lines.pop(); // the JS's .pop()
    }
    lines
}

impl IOHost {
    /// iohost_init minus HalUCP: load configured input files.
    pub fn init(&mut self) -> Result<(), String> {
        for ch in 0..IOHOST_MAX_CHANNEL {
            if let Some(path) = &self.in_files[ch] {
                let content = std::fs::read(path).map_err(|_| {
                    format!(
                        "Cannot open input file for channel {}: {} (ENOENT: no such file or directory)",
                        ch, path
                    )
                })?;
                self.in_lines[ch] = load_input_file(&content);
                self.in_next[ch] = 0;
                self.in_configured[ch] = true;
            }
        }
        Ok(())
    }

    pub fn read_input_line(&mut self, channel: usize) -> Option<String> {
        if channel >= IOHOST_MAX_CHANNEL || !self.in_configured[channel] {
            return None;
        }
        if self.in_next[channel] >= self.in_lines[channel].len() {
            if self.verbose {
                eprintln!("IOHost: Input exhausted on channel {}", channel);
            }
            return None;
        }
        let l = self.in_lines[channel][self.in_next[channel]].clone();
        self.in_next[channel] += 1;
        Some(l)
    }

    pub fn has_file_input(&self, channel: usize) -> bool {
        channel < IOHOST_MAX_CHANNEL
            && self.in_configured[channel]
            && self.in_next[channel] < self.in_lines[channel].len()
    }

    /// iohost_handle_output: no outStreams/callback configured -> stdout.
    pub fn handle_output(text: &str, channel: i32) {
        let ch = channel as usize;
        let _ = ch; // no outFiles opened
        print!("{}", text);
    }
}
