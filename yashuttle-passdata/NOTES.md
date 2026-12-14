# yashuttle-passdata — pinned yaShuttle PASS-library JSON tier (RAGC #48 row 13, batch sw-150)

## Verdict

**DATA-PIN, not a port.** `gui-ported-verdict/NOTES.md` §2 dispositions
`yaShuttle/ported/` as *DATA/legacy-skip*: the 191 `.py` files are superseded
dev tooling (zero runtime consumers — grep evidence in that memo), and the
three PASS-library JSONs are "pinned data".  This crate executes that
disposition for the JSONs: verbatim fixtures + sha256 manifest + a std-only
parser/validator + byte-golden normalized dumps + the lookups the future PASS
tier (error-message reporting, template emission) will consume.  No behaviour
is reimplemented — there is no stock runtime consumer to be byte-identical
with (`grep "ACCESS.json|ERRORLIB.json|TEMPLIB.json" yaGPC2/src yaHALMAT2/src`
→ 0 hits per the memo), so the oracle is the pinned bytes themselves.

## Provenance (all three verified 2026-12-14, `cmp`-identical to stock)

Stock tree: `~/workspace/virtualagc/yaShuttle` (READ-ONLY), copied with
`cp -p`; byte-identity re-proved with `cmp` at copy time.

| fixture | stock path | bytes | sha256 | role |
|---|---|---|---|---|
| `fixtures/ACCESS.json` | `ported/ACCESS.json` | 3 | `ca3d163bab055381827226140568f3bef7eaac187cebd76878e0b63e9e442356` | PASS ACCESS-library stub — literally `{}\n` (0 entries); pinned as-is, emptiness is the pin |
| `fixtures/ERRORLIB.json` | `ported/ERRORLIB.json` | 97,051 | `1d7f669c578733570ef02198386fd3554bf3dc57673b3695f6fe448d7b9ac9ce` | HAL/S-FC PASS1 compiler error library: 697 entries, 8-char fixed-width keys (`"DA9     "`), value = `[severity "0".."5", message, extra?]`; 28 one-line CLASSIFICATION/comment rows mixed in |
| `fixtures/TEMPLIB.json` | `ported/TEMPLIB.json` | 1,898 | `4e7e2a04ee6d4455c6c22fdb13c6650a79f6ede7d76c052d38a310e94d5b8404` | PASS1 template library: 5 entries, keys `@@NAME` (`@@SIMPLE`, `@@SHUTTL`, `@@CPL189/269/264`), value = 80-column-padded source template lines |

`fixtures/SHA256SUMS` is stock-tool (`sha256sum`) output; `tests/pinned.rs`
re-hashes every file against it *and* hard-codes the three hashes, so
mutating either the fixture or the manifest fails independently.

## Structure census (measured on the pinned bytes, 2026-12-14)

- All three files: JSON object, string keys, value = array of 1..9 strings;
  ASCII-only (0 codepoints > 127 anywhere); no duplicate keys (697 parsed rows
  = 697 keys).
- ERRORLIB: all keys exactly 8 chars; severities `{'0':2,'1':31,'2':546,
  '3':39,'4':40,'5':10}` on the 668 error rows; the other 29 rows are
  one-line CLASSIFICATION headers or `Yx1nn -` intro rows whose "severity"
  slot holds text — kept verbatim, no schema policing beyond the memo's DATA
  contract.
- TEMPLIB: line values carry trailing space padding to col 80 (10 lines);
  the parser and the dump preserve it byte-for-byte (pinned by the golden).

## Port map / API

| surface | rust | notes |
|---|---|---|
| (no stock consumer) | `PassLib::parse(name, json)` | contract parser (below); `#![forbid(unsafe_code)]`, std-only, zero deps |
| manifest check | `load_fixture(dir, name)` | reads `fixtures/<name>`, verifies against `SHA256SUMS` with an in-crate SHA-256 (FIPS 180-4, verified against the three standard vectors), then parse+validate |
| exact key lookup | `PassLib::get(key)` | verbatim key incl. fixed-width padding |
| PASS-code lookup | `PassLib::get_code(code)` | trims + ASCII-case-folds both sides, so `"da9"` hits `"DA9     "` and `"@@cpl189"` hits `"@@CPL189"` — the shape a PASS error-reporting tier needs |
| byte golden | `PassLib::normalized_dump(sha)` | `# <name> sha256=<src> entries=<n>` header + one line per entry, keys in byte order, fields tab-separated, values verbatim; pinned in `tests/golden/*.dump.txt` |

Parser contract: top-level object; non-empty string keys; values are non-empty
arrays of strings; full JSON string-escape grammar incl. `\uXXXX` and
surrogate pairs; duplicate keys rejected; trailing data rejected; raw control
chars in strings rejected.  shortcut: numbers/true/false/null and nested
objects are rejected outright — none occur in any PASS library; extend the
parser (do not loosen the contract) if a future library needs them.

## Goldens

`tests/golden/{ACCESS,ERRORLIB,TEMPLIB}.json.dump.txt` = 1 / 698 / 6 lines
(header + one row per entry), byte-compared in `tests/pinned.rs`.  The dump is
a pure function of (fixture bytes), and the fixture bytes are sha-pinned, so
the golden transitively pins every byte of every entry incl. padding.
Regenerate only with `oracle/gen_goldens.sh` + review — goldens may move only
with a NOTES-justified fixture-provenance change.

## Poison recipe (executable)

`oracle/poison.py` — preamble v2(b): each mutant = one literal/anchor edit to
the validator, applied to a **unique mkdtemp copy** with its own
`CARGO_TARGET_DIR`, run **sequentially**, in its own session
(`start_new_session=True`) with `killpg(SIGKILL)` on a 600 s timeout
(timeout/hang = killed).  Anchors assert uniqueness before applying.

Mutant classes: 8 SHA-256 core edits (K[0], H[0], pad byte, length ×8, both
big-sigma rotate sets, schedule s0, length endianness — each killed by the
manifest test, the FIPS vectors, or the dump-header sha), 8 parser-contract
arms (duplicate key, empty key, empty array, trailing data, control char,
`\n` escape, surrogate base/shift), and 6 lookup/dump edits (both case-folds,
key trim, dump separator, header sha, header count).

Last run: **22/22 killed, 0 survivors** (log of record:
`/tmp/passdata-poison-20261214.log`).  One test gap was closed pre-run, not
post-survivor: the surrogate-pair combine (`<< 10`) had no exercising test
until `escapes_and_unicode` grew a real `\uD83E\uDD80` case — found by
mutant-design review before the first full matrix run, so no written
equivalence proof was needed anywhere (survivor gate: vacuous).

## Reproduce

```
source ~/.cargo/env
oracle/run_tests.sh        # cargo test -j2, RUST_TEST_THREADS=1, mkdtemp copy
oracle/gen_goldens.sh      # regenerate tests/golden (diff must be empty)
python3 oracle/poison.py   # mutation matrix (sequential, v2b sandboxes)
```

The crate is deliberately NOT a member of the ragc root `[workspace]` and
carries no `[workspace]` stanza; both scripts test a scratch copy with an
appended empty `[workspace]` instead (adta/sw-150 precedent).

## Scope notes

- Nothing in `ported/` beyond the three JSONs is pinned: the 191 `.py` are
  legacy-skip per the memo, and `PASS1.PROCS/*.hal` provenance belongs to the
  fixture tier (build_hal_fixtures.sh), not here.
- No fake kills: there are no stock-code arms to mirror (this is a data tier);
  the matrix poisons the validator/parser that *this* crate introduces, which
  is the observable surface.
