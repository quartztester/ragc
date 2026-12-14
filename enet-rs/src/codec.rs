//! Port of `compress.c`: adaptive order-2 PPM range coder used for the
//! ENET_PROTOCOL_HEADER_FLAG_COMPRESSED wire payload.
//!
//! The stock code does pointer arithmetic over a 4096-entry `ENetSymbol`
//! array; here the identical layout is index arithmetic. All u8/u16 fields
//! wrap exactly like the C types. `None` corresponds to a stock `return 0`.
//! `ENET_CONTEXT_EXCLUSION` is `#undef`ed in the stock source, so the
//! exclusion branches are not ported.

#[derive(Clone, Copy, Default)]
struct Sym {
    value: u8,
    count: u8,
    under: u16,
    left: u16,
    right: u16,
    symbols: u16,
    escapes: u16,
    total: u16,
    parent: u16,
}

// adaptation constants (compress.c enum)
const TOP: u32 = 1 << 24;
const BOTTOM: u32 = 1 << 16;
const CONTEXT_SYMBOL_DELTA: u16 = 3;
const CONTEXT_SYMBOL_MINIMUM: u16 = 1;
const CONTEXT_ESCAPE_MINIMUM: u16 = 1;
const SUBCONTEXT_ORDER: usize = 2;
const SUBCONTEXT_SYMBOL_DELTA: u16 = 2;
const SUBCONTEXT_ESCAPE_DELTA: u16 = 5;

const SYMBOLS: usize = 4096;

pub struct RangeCoder {
    syms: Vec<Sym>,
}

impl Default for RangeCoder {
    fn default() -> Self {
        Self::new()
    }
}

impl RangeCoder {
    pub fn new() -> Self {
        RangeCoder { syms: vec![Sym::default(); SYMBOLS] }
    }

    /// ENET_SYMBOL_CREATE
    fn create(&mut self, next: &mut usize, value: u8, count: u8) -> usize {
        let idx = *next;
        *next += 1;
        self.syms[idx] = Sym {
            value,
            count,
            under: count as u16,
            ..Sym::default()
        };
        idx
    }

    /// ENET_CONTEXT_CREATE
    fn create_ctx(&mut self, next: &mut usize, escapes: u16, minimum: u16) -> usize {
        let idx = self.create(next, 0, 0);
        self.syms[idx].escapes = escapes;
        self.syms[idx].total = escapes.wrapping_add(256 * minimum);
        idx
    }

    /// enet_symbol_rescale
    fn rescale(&mut self, mut symbol: usize) -> u16 {
        let mut total: u16 = 0;
        loop {
            let c = self.syms[symbol].count;
            let c = c.wrapping_sub(c >> 1);
            self.syms[symbol].count = c;
            let mut under = c as u16;
            let left = self.syms[symbol].left;
            if left != 0 {
                under = under.wrapping_add(self.rescale(symbol + left as usize));
            }
            self.syms[symbol].under = under;
            total = total.wrapping_add(under);
            let right = self.syms[symbol].right;
            if right == 0 {
                break;
            }
            symbol += right as usize;
        }
        total
    }

    /// ENET_CONTEXT_RESCALE
    fn ctx_rescale(&mut self, context: usize, minimum: u16) {
        let sy = self.syms[context].symbols;
        self.syms[context].total = if sy != 0 { self.rescale(context + sy as usize) } else { 0 };
        let e = self.syms[context].escapes;
        let e = e.wrapping_sub(e >> 1);
        self.syms[context].escapes = e;
        self.syms[context].total =
            self.syms[context].total.wrapping_add(e).wrapping_add(256 * minimum);
    }

    /// ENET_CONTEXT_ENCODE: returns (symbol, under, count)
    fn ctx_encode(
        &mut self,
        next: &mut usize,
        context: usize,
        value: u8,
        update: u16,
        minimum: u16,
    ) -> (usize, u16, u16) {
        let mut under: u16 = (value as u16).wrapping_mul(minimum);
        let mut count: u16 = minimum;
        let sy = self.syms[context].symbols;
        if sy == 0 {
            let s = self.create(next, value, update as u8);
            self.syms[context].symbols = (s - context) as u16;
            return (s, under, count);
        }
        let mut node = context + sy as usize;
        let symbol;
        loop {
            let nv = self.syms[node].value;
            if value < nv {
                self.syms[node].under = self.syms[node].under.wrapping_add(update);
                let l = self.syms[node].left;
                if l != 0 {
                    node += l as usize;
                    continue;
                }
                let s = self.create(next, value, update as u8);
                self.syms[node].left = (s - node) as u16;
                symbol = s;
            } else if value > nv {
                under = under.wrapping_add(self.syms[node].under);
                let r = self.syms[node].right;
                if r != 0 {
                    node += r as usize;
                    continue;
                }
                let s = self.create(next, value, update as u8);
                self.syms[node].right = (s - node) as u16;
                symbol = s;
            } else {
                count = count.wrapping_add(self.syms[node].count as u16);
                under =
                    under.wrapping_add(self.syms[node].under.wrapping_sub(self.syms[node].count as u16));
                self.syms[node].under = self.syms[node].under.wrapping_add(update);
                self.syms[node].count = self.syms[node].count.wrapping_add(update as u8);
                symbol = node;
            }
            break;
        }
        (symbol, under, count)
    }

    /// ENET_CONTEXT_DECODE (TRY / ROOT variants). `root == false` is the TRY
    /// variant where missing nodes fail the stream (`return 0`); `root ==
    /// true` computes and inserts the missing value.
    /// Returns (symbol, value, under, count).
    fn ctx_decode(
        &mut self,
        next: &mut usize,
        context: usize,
        code: u16,
        update: u16,
        minimum: u16,
        root: bool,
    ) -> Option<(usize, u8, u16, u16)> {
        let mut under: u16 = 0;
        let mut count: u16 = minimum;
        let mut value: u8 = 0;
        let sy = self.syms[context].symbols;
        if sy == 0 {
            // createRoot
            if !root {
                return None;
            }
            value = (code / minimum) as u8;
            under = code.wrapping_sub(code % minimum);
            let s = self.create(next, value, update as u8);
            self.syms[context].symbols = (s - context) as u16;
            return Some((s, value, under, count));
        }
        let mut node = context + sy as usize;
        let symbol;
        loop {
            let after = under
                .wrapping_add(self.syms[node].under)
                .wrapping_add((self.syms[node].value as u16 + 1).wrapping_mul(minimum));
            let before = self.syms[node].count as u16 + minimum;
            if code >= after {
                // visitNode (no-op without exclusions), then right/createRight
                under = under.wrapping_add(self.syms[node].under);
                let r = self.syms[node].right;
                if r != 0 {
                    node += r as usize;
                    continue;
                }
                if !root {
                    return None;
                }
                value = ((self.syms[node].value as u16 + 1 + (code.wrapping_sub(after)) / minimum)) as u8;
                under = code.wrapping_sub(code.wrapping_sub(after) % minimum);
                let s = self.create(next, value, update as u8);
                self.syms[node].right = (s - node) as u16;
                symbol = s;
            } else if code < after.wrapping_sub(before) {
                self.syms[node].under = self.syms[node].under.wrapping_add(update);
                let l = self.syms[node].left;
                if l != 0 {
                    node += l as usize;
                    continue;
                }
                if !root {
                    return None;
                }
                let t = after.wrapping_sub(before).wrapping_sub(code).wrapping_sub(1);
                value = (((self.syms[node].value as u16)
                    .wrapping_sub(1))
                    .wrapping_sub(t / minimum)) as u8;
                under = code.wrapping_sub(t % minimum);
                let s = self.create(next, value, update as u8);
                self.syms[node].left = (s - node) as u16;
                symbol = s;
            } else {
                value = self.syms[node].value;
                count = count.wrapping_add(self.syms[node].count as u16);
                under = after.wrapping_sub(before);
                self.syms[node].under = self.syms[node].under.wrapping_add(update);
                self.syms[node].count = self.syms[node].count.wrapping_add(update as u8);
                symbol = node;
            }
            break;
        }
        Some((symbol, value, under, count))
    }

    /// `enet_range_coder_compress` over a buffer chain (stock ENetBuffer
    /// list; bytes are consumed as concatenation). None on stock failure
    /// (empty input / output limit exhausted mid-stream).
    pub fn compress(&mut self, buffers: &[&[u8]], out_limit: usize) -> Option<Vec<u8>> {
        let total_in: usize = buffers.iter().map(|b| b.len()).sum();
        if buffers.is_empty() || total_in == 0 {
            return None;
        }
        let mut enc = EncState { low: 0, range: !0 };
        let mut out: Vec<u8> = Vec::new();
        let mut next: usize = 0;
        let mut predicted: usize = 0;
        let mut order: usize = 0;
        let mut root = self.create_ctx(&mut next, CONTEXT_ESCAPE_MINIMUM, CONTEXT_SYMBOL_MINIMUM);

        for buf in buffers.iter() {
            for &value in buf.iter() {
                let mut matched = false;
                // C's `enet_uint16 *parent = &predicted`, then &symbol->parent
                let mut parent: Option<usize> = None;
                let mut subcontext = predicted;
                while subcontext != root {
                    let (symbol, under, count) =
                        self.ctx_encode(&mut next, subcontext, value, SUBCONTEXT_SYMBOL_DELTA, 0);
                    match parent {
                        None => predicted = symbol,
                        Some(p) => self.syms[p].parent = symbol as u16,
                    }
                    parent = Some(symbol);

                    let total = self.syms[subcontext].total;
                    let escapes = self.syms[subcontext].escapes;
                    if count > 0 {
                        enc.encode(escapes.wrapping_add(under), count, total, &mut out, out_limit)?;
                    } else {
                        if escapes > 0 && escapes < total {
                            enc.encode(0, escapes, total, &mut out, out_limit)?;
                        }
                        self.syms[subcontext].escapes =
                            self.syms[subcontext].escapes.wrapping_add(SUBCONTEXT_ESCAPE_DELTA);
                        self.syms[subcontext].total =
                            self.syms[subcontext].total.wrapping_add(SUBCONTEXT_ESCAPE_DELTA);
                    }
                    self.syms[subcontext].total =
                        self.syms[subcontext].total.wrapping_add(SUBCONTEXT_SYMBOL_DELTA);
                    let total = self.syms[subcontext].total;
                    if count > 0xFF - 2 * SUBCONTEXT_SYMBOL_DELTA
                        || total > (BOTTOM - 0x100) as u16
                    {
                        self.ctx_rescale(subcontext, 0);
                    }
                    if count > 0 {
                        matched = true;
                        break;
                    }
                    subcontext = self.syms[subcontext].parent as usize;
                }
                if !matched {
                    let (symbol, under, count) = self.ctx_encode(
                        &mut next,
                        root,
                        value,
                        CONTEXT_SYMBOL_DELTA,
                        CONTEXT_SYMBOL_MINIMUM,
                    );
                    match parent {
                        None => predicted = symbol,
                        Some(p) => self.syms[p].parent = symbol as u16,
                    }
                    let total = self.syms[root].total;
                    let escapes = self.syms[root].escapes;
                    enc.encode(escapes.wrapping_add(under), count, total, &mut out, out_limit)?;
                    self.syms[root].total =
                        self.syms[root].total.wrapping_add(CONTEXT_SYMBOL_DELTA);
                    let total = self.syms[root].total;
                    if count > 0xFF - 2 * CONTEXT_SYMBOL_DELTA + CONTEXT_SYMBOL_MINIMUM
                        || total > (BOTTOM - 0x100) as u16
                    {
                        self.ctx_rescale(root, CONTEXT_SYMBOL_MINIMUM);
                    }
                }
                // nextInput
                if order >= SUBCONTEXT_ORDER {
                    predicted = self.syms[predicted].parent as usize;
                } else {
                    order += 1;
                }
                if next >= SYMBOLS - SUBCONTEXT_ORDER {
                    next = 0;
                    root = self.create_ctx(&mut next, CONTEXT_ESCAPE_MINIMUM, CONTEXT_SYMBOL_MINIMUM);
                    predicted = 0;
                    order = 0;
                }
            }
        }

        // ENET_RANGE_CODER_FLUSH
        while enc.low != 0 {
            push(&mut out, (enc.low >> 24) as u8, out_limit)?;
            enc.low <<= 8;
        }
        Some(out)
    }

    /// `enet_range_coder_decompress`. None on stock failure (empty input,
    /// unformattable stream, output limit exhausted).
    pub fn decompress(&mut self, in_data: &[u8], out_limit: usize) -> Option<Vec<u8>> {
        if in_data.is_empty() {
            return None;
        }
        let mut out: Vec<u8> = Vec::new();
        let mut low: u32 = 0;
        let mut code: u32 = 0;
        let mut range: u32 = !0;
        let mut pos: usize = 0;
        let mut next: usize = 0;
        let mut predicted: usize = 0;
        let mut order: usize = 0;
        let mut root = self.create_ctx(&mut next, CONTEXT_ESCAPE_MINIMUM, CONTEXT_SYMBOL_MINIMUM);

        // ENET_RANGE_CODER_SEED
        for shift in [24u32, 16, 8, 0] {
            if pos < in_data.len() {
                code |= (in_data[pos] as u32) << shift;
                pos += 1;
            }
        }

        loop {
            let mut value: u8 = 0;
            let mut parent: Option<usize> = None;
            let mut subcontext = predicted;
            let mut bottom: usize = 0;
            let mut patched_from = false;

            while subcontext != root {
                let escapes = self.syms[subcontext].escapes;
                if escapes == 0 {
                    subcontext = self.syms[subcontext].parent as usize;
                    continue;
                }
                let total = self.syms[subcontext].total;
                if escapes >= total {
                    subcontext = self.syms[subcontext].parent as usize;
                    continue;
                }
                let mut code16 = read(&mut low, &mut code, &mut range, total);
                if code16 < escapes {
                    decode(0, escapes, in_data, &mut pos, &mut low, &mut code, &mut range);
                    subcontext = self.syms[subcontext].parent as usize;
                    continue;
                }
                code16 = code16.wrapping_sub(escapes);
                let (symbol, v, under, count) =
                    self.ctx_decode(&mut next, subcontext, code16, SUBCONTEXT_SYMBOL_DELTA, 0, false)?;
                value = v;
                bottom = symbol;
                let es = self.syms[subcontext].escapes;
                decode(es.wrapping_add(under), count, in_data, &mut pos, &mut low, &mut code, &mut range);
                self.syms[subcontext].total =
                    self.syms[subcontext].total.wrapping_add(SUBCONTEXT_SYMBOL_DELTA);
                let tot = self.syms[subcontext].total;
                if count > 0xFF - 2 * SUBCONTEXT_SYMBOL_DELTA || tot > (BOTTOM - 0x100) as u16 {
                    self.ctx_rescale(subcontext, 0);
                }
                patched_from = true;
                break;
            }

            if !patched_from {
                let total = self.syms[root].total;
                let mut code16 = read(&mut low, &mut code, &mut range, total);
                let root_escapes = self.syms[root].escapes;
                if code16 < root_escapes {
                    decode(0, root_escapes, in_data, &mut pos, &mut low, &mut code, &mut range);
                    break;
                }
                code16 = code16.wrapping_sub(root_escapes);
                let (symbol, v, under, count) = self.ctx_decode(
                    &mut next,
                    root,
                    code16,
                    CONTEXT_SYMBOL_DELTA,
                    CONTEXT_SYMBOL_MINIMUM,
                    true,
                )?;
                value = v;
                bottom = symbol;
                let es = self.syms[root].escapes;
                decode(es.wrapping_add(under), count, in_data, &mut pos, &mut low, &mut code, &mut range);
                self.syms[root].total =
                    self.syms[root].total.wrapping_add(CONTEXT_SYMBOL_DELTA);
                let tot = self.syms[root].total;
                if count > 0xFF - 2 * CONTEXT_SYMBOL_DELTA + CONTEXT_SYMBOL_MINIMUM
                    || tot > (BOTTOM - 0x100) as u16
                {
                    self.ctx_rescale(root, CONTEXT_SYMBOL_MINIMUM);
                }
                subcontext = root;
            }

            // patchContexts
            {
                let mut patch = predicted;
                while patch != subcontext {
                    let (symbol, _u, count) =
                        self.ctx_encode(&mut next, patch, value, SUBCONTEXT_SYMBOL_DELTA, 0);
                    match parent {
                        None => predicted = symbol,
                        Some(p) => self.syms[p].parent = symbol as u16,
                    }
                    parent = Some(symbol);
                    if count == 0 {
                        self.syms[patch].escapes =
                            self.syms[patch].escapes.wrapping_add(SUBCONTEXT_ESCAPE_DELTA);
                        self.syms[patch].total =
                            self.syms[patch].total.wrapping_add(SUBCONTEXT_ESCAPE_DELTA);
                    }
                    self.syms[patch].total =
                        self.syms[patch].total.wrapping_add(SUBCONTEXT_SYMBOL_DELTA);
                    let tot = self.syms[patch].total;
                    if count > 0xFF - 2 * SUBCONTEXT_SYMBOL_DELTA || tot > (BOTTOM - 0x100) as u16 {
                        self.ctx_rescale(patch, 0);
                    }
                    patch = self.syms[patch].parent as usize;
                }
                match parent {
                    None => predicted = bottom,
                    Some(p) => self.syms[p].parent = bottom as u16,
                }
            }

            push(&mut out, value, out_limit)?;

            if order >= SUBCONTEXT_ORDER {
                predicted = self.syms[predicted].parent as usize;
            } else {
                order += 1;
            }
            if next >= SYMBOLS - SUBCONTEXT_ORDER {
                next = 0;
                root = self.create_ctx(&mut next, CONTEXT_ESCAPE_MINIMUM, CONTEXT_SYMBOL_MINIMUM);
                predicted = 0;
                order = 0;
            }
        }
        Some(out)
    }
}

struct EncState {
    low: u32,
    range: u32,
}

impl EncState {
    /// ENET_RANGE_CODER_ENCODE
    fn encode(&mut self, under: u16, count: u16, total: u16, out: &mut Vec<u8>, out_limit: usize) -> Option<()> {
        self.range /= total as u32;
        self.low = self.low.wrapping_add((under as u32).wrapping_mul(self.range));
        self.range = self.range.wrapping_mul(count as u32);
        loop {
            if (self.low ^ self.low.wrapping_add(self.range)) >= TOP {
                if self.range >= BOTTOM {
                    break;
                }
                self.range = self.low.wrapping_neg() & (BOTTOM - 1);
            }
            push(out, (self.low >> 24) as u8, out_limit)?;
            self.range <<= 8;
            self.low <<= 8;
        }
        Some(())
    }
}

fn push(out: &mut Vec<u8>, b: u8, limit: usize) -> Option<()> {
    if out.len() >= limit {
        return None;
    }
    out.push(b);
    Some(())
}

/// ENET_RANGE_CODER_READ
fn read(low: &mut u32, code: &mut u32, range: &mut u32, total: u16) -> u16 {
    *range /= total as u32;
    (code.wrapping_sub(*low) / *range) as u16
}

/// ENET_RANGE_CODER_DECODE
fn decode(
    under: u16,
    count: u16,
    in_data: &[u8],
    pos: &mut usize,
    low: &mut u32,
    code: &mut u32,
    range: &mut u32,
) {
    *low = low.wrapping_add((under as u32).wrapping_mul(*range));
    *range = range.wrapping_mul(count as u32);
    loop {
        if (*low ^ low.wrapping_add(*range)) >= TOP {
            if *range >= BOTTOM {
                break;
            }
            *range = low.wrapping_neg() & (BOTTOM - 1);
        }
        *code <<= 8;
        if *pos < in_data.len() {
            *code |= in_data[*pos] as u32;
            *pos += 1;
        }
        *range <<= 8;
        *low <<= 8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trivial_roundtrip() {
        let mut rc = RangeCoder::new();
        let data = b"hello world";
        let c = rc.compress(&[data], 4096).unwrap();
        let mut rc2 = RangeCoder::new();
        let d = rc2.decompress(&c, 4096).unwrap();
        assert_eq!(d, data);
    }

    #[test]
    fn empty_fails() {
        let mut rc = RangeCoder::new();
        assert_eq!(rc.compress(&[b""], 4096), None);
        let mut rc2 = RangeCoder::new();
        assert_eq!(rc2.decompress(&[], 4096), None);
    }
}