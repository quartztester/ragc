# sw-152 gemini-audit — GeminiCatchUpandRendezvousProgram DATA-row parity audit

Audits the #48 parity-table row added by sw-152 recon (e308111):

> GeminiCatchUpandRendezvousProgram ... **DATA row** — program sources consumed by
> the yaobc-rs runtime; parity = pinned files (+ optional .obc program fixtures
> assembled via yaasm-rs when that row lands); EVIDENCE-SKIP for Rust.

**Verdict: FALSE CLAIM.** yaobc-rs consumes none of these files; nothing in ragc
does. No vendoring performed. Proposed corrected row wording below.

## 1. Inventory (stock tree @ virtualagc f5e749fa9e5b, measured 2026-12-15)

35 files (20 .f FORTRAN + 10 .s IBM BAL + 4 .c + Makefile),
134,923 bytes total (~132 KB). **No .yul/.bsc/.cards/.ba files exist in this
folder** (the only .yul files in the stock tree are in Sunburst120/); the source
data artifacts here are .f/.s/.c.

| file | bytes | sha256 |
|---|---|---|
| AGE.f | 756 | a6aa72963e7b540a6eaddc49619b71799d227c960e2b8656f44acdfa29246d53 |
| ALIGNP.f | 1109 | b09912ad7b11951dde17d480464e0ebd7691b4ef49208b713a330898de7dc467 |
| ASCENT.f | 894 | e39e4ef4a36625f3f4363af28df704fb1b686c13f095a49536ebe186dffa3afe |
| ASM.c | 1145 | 051ee4e5b90d472f2df033780588e8170e10d36a9cb2959d7c7e0c3569985d1b |
| BENCH7.f | 13280 | 119a3726a0952b258798954f56e06e608513cd5675574934ce241139c37c4fdd |
| DSBENB.s | 985 | 368c1222fa6ce71b79fc4a3b9ca7e92e836e7940385ce730ec27c988cfba3312 |
| ERRANG.f | 1387 | e6a1660c5f56ad990a10d7664232e1b6bcc7e512d958bded57b0386dd04a6ba3 |
| GANG.f | 1854 | daad725a63e291a17e806a75128e563b65a98fca49e671b54a121b5e0c49e202 |
| GEXEC.f | 4212 | 6530c8141a40607127ed1a7091ce6675fb4218fcf47371dde6541138cb990c7c |
| GEXECB.f | 4129 | 0a1249212df1b13f873b1aac93ff48f0e4625bdb57838ee0dc5e15b6effb9ad9 |
| GONOGO.f | 765 | 9cc776dfccc913576d99f02d3de52672433745d77ec06f6681579746ccf89523 |
| HDA7.s | 838 | c6d9c8d64a18df08ea4b8f3d7837acc94f22a029320df73c6bc50e8a3e8d1c5c |
| HDA9.s | 838 | 16c46fc94a3efab578df2ab781b763f0ef6b61075952b20aa1b068b7295a836d |
| IDS.f | 1638 | f7b2a75c57a43d46968d2bbe0576799b31010f98112de9b617bf53e4e931b93d |
| INSERT.f | 914 | 609d1de5857053b1e19668026dba0476fd4b9d2359edc2a31f145b283a59e1c6 |
| INTRINSIC.f | 1675 | b622d15f6da8ecbc39a7d525f7e2d4b077599ff2ee2d3d9c14754cd23605a695 |
| ISZS.f | 1265 | 5999b8afaddc72485582d12e369957b556d66646d435b7bc841a579ff72a5a8f |
| KEYCN.s | 861 | 8db45e1d0e0affc8e124146facc81f84fa5c0364c14fa47320c49d4d52d8d8df |
| KEYS.s | 1022 | 73870d05a123220070e53ef991b91dfd7812975fed2ff607d48a6b1bdbc92329 |
| LDB6.s | 839 | 4af85a84a0c45292414aac184341a1036c58bf111af59ca3f25eb74ae6ba6f77 |
| MAIN7.f | 38458 | 70cf4ed9b6ab84e4d7a98896fe3312f2eebebd9b68440d8dfcea81ae62dfb5c4 |
| MEDP3.c | 13248 | fe12c11a81c9d7e36894c6fd752bdddab6acf47088a98e4e072b11c61761f730 |
| MEDP3.s | 2980 | 4f875e5939b59698221ab559e833b64323c8afb7df6a923ca8f705addab5e745 |
| Makefile | 4263 | 64dc80698c5cd8b743b9cd9fee88f41333b89fa6eac33952dfda7500cb77deac |
| QUANT.f | 968 | a316d49a9b274fdac969912c41ad435db4bc8898b756b1d41fc491715741809a |
| REENT.f | 892 | c4ad9ab758278315bb1efb576f52ff9dfb5567fdb0343784af698cc512013cd0 |
| RNDZ.f | 12210 | 1b5ad5af6b5d0601b7f6a99079ebc615b3f5efa7125394a4df0b032756a859dc |
| SELFLD.s | 8486 | 57dda14f5ecfa508fbf98b499390b3d12926098948b099aca2edb10c3ce4ec2d |
| SENSE.c | 2189 | 03bf75411325a0698085e58c729ccd4f5dfd139a8ace4b0439002a42a954df6b |
| SKIPN.s | 1415 | c3bbcbbfe86bf6c75bb06f641848f39d2418bc5a8f35616986276887675bd983 |
| STATE.f | 2750 | 33fb178e19f0303bda9591a5f9900c8de634e1d77f4265bed6cce27549fdefde |
| TCTRL.c | 1582 | fdfde0d05f270cfc18ac07ce945d8c2db5594509c0ff4dd02d2105fce6a878e6 |
| TCTRL.s | 3420 | 5bdb6344898990fe8d99a7067b406b798adc0de9a25413466380b47264534e2d |
| TDPRED.f | 894 | 918dc22d27c60bba7f336d092bc1d0a93f49f06a425f96a3b7c1aac044daf78a |
| WAIT5.f | 762 | 560a4e1956b80270e6ed145e44aa691189cdcd6a01db378e2798f61a5cd759ed |

## 2. Consumption grep (ragc master e255b62)

- `grep -riE 'GeminiCatchUp|CatchUp'` repo-wide (excl .git): matches only
  `yashuttle-RECON/NEXT-BATCH.md` (the recon doc that made the claim) and
  unrelated substrings (`idle_catchup` pacing knobs, `tgt_catch_up` in vehdyn).
- All 35 basenames (MAIN7, BENCH7, GEXEC, MEDP3, SELFLD, HDA7, HDA9, TCTRL, ...)
  grepped in `yaobc-rs/`, `yaags-rs/`, `dsky-rs/`, `dskyb1-rs/`: **zero hits**.
  The only `RNDZ` match is the yaPanel widget `pcdp-rotary-rndz` (from
  yaPanel.coordinates, a yaPanel artifact — unrelated to this folder).
- `git ls-files | grep -iE 'MAIN7|BENCH7|SELFLD|MEDP3|\.obc$'`: no CatchUp file
  and **no .obc file of any kind** is vendored in ragc.

## 3. Why the claim is structurally wrong (not just "not yet wired")

- The program is 1965 **ground-based IBM 7090/7094 simulation** software, not a
  Gemini OBC program. Makefile header: "The source code is a mixed FORTRAN II and
  IBM 7090/7094 assembly-language program... no modern computer runs IBM
  7090/7094 machine code". SELFLD.s header: "IBM 7090/7094 ASSEMBLY-LANGUAGE
  SUBROUTINE... PART OF THE ORIGINAL 1965 SIMULATION PROGRAM".
- The only stock "runtime" is gfortran on the transformed .f files; the .s files
  are **ignored even by the stock build** (replaced by FORTRAN work-alikes in
  ASM.f). There is nothing for an OBC emulator to run.
- yaobc-rs is a port of yaOBC.c (Gemini OBC emulator core, #48 row 6). Its test
  fixtures (obc_*.in/.out, panel_*.in/.out, yaPanel.coordinates) are all
  probe-generated from stock yaOBC.c/yaPanel.cpp. `Obc` has no program-deck
  loader (`Obc::new()`; the symbol/listing loader is document-skipped per
  yaobc-rs/NOTES.md); its only file surface is runtime .io snapshots.
- The "optional .obc fixtures assembled via yaasm-rs" clause fails too: no .obc
  exists for this program; all 7 stock .obc files live under yaASM/ and
  yaPanel/, and yaASM (Gemini OBC assembler) cannot assemble IBM 7094 BAL.

## 4. Proposed row wording (replaces the current #48 row H; owner posts)

> GeminiCatchUpandRendezvousProgram (35 files: 20 .f FORTRAN II + 10 .s IBM
> 7090/7094 BAL + 4 .c + Makefile, 134,923 B): **FALSE CLAIM corrected —
> EVIDENCE-SKIP.** 1965 Gemini 7/6 catch-up/rendezvous ground simulation for the
> IBM 7090/7094 (Makefile/SELFLD.s headers); yaobc-rs (yaOBC emulator) consumes
> zero files from this folder (grep-zero repo-wide, no fixtures, no path
> strings; no .obc derivable — .s is IBM BAL, not OBC asm). No Rust, no vendored
> data, no tests. Provenance-only pin available on request (draft
> provenance.tsv in gemini-audit/NOTES.md appendix, 132 KB, all public-domain).
> Evidence: gemini-audit/NOTES.md (sw-152-gemini-audit).

If the owner still wants a DATA row for archival reasons only (no consumer),
the candidate pin set is all 35 files (134,923 B, well under the 2 MB pin
budget), using the halmat2-fixtures/h5 provenance.tsv schema — draft below,
**not vendored** (ponytail: don't pin data nothing reads until the owner says so).

## 5. Draft provenance.tsv rows (schema: file, commit, sha256, bytes, license, url — drafted, NOT vendored)

```
AGE.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	a6aa72963e7b540a6eaddc49619b71799d227c960e2b8656f44acdfa29246d53	756	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/AGE.f
ALIGNP.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	b09912ad7b11951dde17d480464e0ebd7691b4ef49208b713a330898de7dc467	1109	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/ALIGNP.f
ASCENT.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	e39e4ef4a36625f3f4363af28df704fb1b686c13f095a49536ebe186dffa3afe	894	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/ASCENT.f
ASM.c	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	051ee4e5b90d472f2df033780588e8170e10d36a9cb2959d7c7e0c3569985d1b	1145	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/ASM.c
BENCH7.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	119a3726a0952b258798954f56e06e608513cd5675574934ce241139c37c4fdd	13280	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/BENCH7.f
DSBENB.s	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	368c1222fa6ce71b79fc4a3b9ca7e92e836e7940385ce730ec27c988cfba3312	985	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/DSBENB.s
ERRANG.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	e6a1660c5f56ad990a10d7664232e1b6bcc7e512d958bded57b0386dd04a6ba3	1387	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/ERRANG.f
GANG.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	daad725a63e291a17e806a75128e563b65a98fca49e671b54a121b5e0c49e202	1854	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/GANG.f
GEXEC.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	6530c8141a40607127ed1a7091ce6675fb4218fcf47371dde6541138cb990c7c	4212	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/GEXEC.f
GEXECB.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	0a1249212df1b13f873b1aac93ff48f0e4625bdb57838ee0dc5e15b6effb9ad9	4129	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/GEXECB.f
GONOGO.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	9cc776dfccc913576d99f02d3de52672433745d77ec06f6681579746ccf89523	765	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/GONOGO.f
HDA7.s	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	c6d9c8d64a18df08ea4b8f3d7837acc94f22a029320df73c6bc50e8a3e8d1c5c	838	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/HDA7.s
HDA9.s	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	16c46fc94a3efab578df2ab781b763f0ef6b61075952b20aa1b068b7295a836d	838	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/HDA9.s
IDS.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	f7b2a75c57a43d46968d2bbe0576799b31010f98112de9b617bf53e4e931b93d	1638	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/IDS.f
INSERT.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	609d1de5857053b1e19668026dba0476fd4b9d2359edc2a31f145b283a59e1c6	914	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/INSERT.f
INTRINSIC.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	b622d15f6da8ecbc39a7d525f7e2d4b077599ff2ee2d3d9c14754cd23605a695	1675	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/INTRINSIC.f
ISZS.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	5999b8afaddc72485582d12e369957b556d66646d435b7bc841a579ff72a5a8f	1265	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/ISZS.f
KEYCN.s	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	8db45e1d0e0affc8e124146facc81f84fa5c0364c14fa47320c49d4d52d8d8df	861	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/KEYCN.s
KEYS.s	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	73870d05a123220070e53ef991b91dfd7812975fed2ff607d48a6b1bdbc92329	1022	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/KEYS.s
LDB6.s	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	4af85a84a0c45292414aac184341a1036c58bf111af59ca3f25eb74ae6ba6f77	839	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/LDB6.s
MAIN7.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	70cf4ed9b6ab84e4d7a98896fe3312f2eebebd9b68440d8dfcea81ae62dfb5c4	38458	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/MAIN7.f
MEDP3.c	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	fe12c11a81c9d7e36894c6fd752bdddab6acf47088a98e4e072b11c61761f730	13248	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/MEDP3.c
MEDP3.s	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	4f875e5939b59698221ab559e833b64323c8afb7df6a923ca8f705addab5e745	2980	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/MEDP3.s
Makefile	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	64dc80698c5cd8b743b9cd9fee88f41333b89fa6eac33952dfda7500cb77deac	4263	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/Makefile
QUANT.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	a316d49a9b274fdac969912c41ad435db4bc8898b756b1d41fc491715741809a	968	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/QUANT.f
REENT.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	c4ad9ab758278315bb1efb576f52ff9dfb5567fdb0343784af698cc512013cd0	892	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/REENT.f
RNDZ.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	1b5ad5af6b5d0601b7f6a99079ebc615b3f5efa7125394a4df0b032756a859dc	12210	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/RNDZ.f
SELFLD.s	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	57dda14f5ecfa508fbf98b499390b3d12926098948b099aca2edb10c3ce4ec2d	8486	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/SELFLD.s
SENSE.c	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	03bf75411325a0698085e58c729ccd4f5dfd139a8ace4b0439002a42a954df6b	2189	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/SENSE.c
SKIPN.s	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	c3bbcbbfe86bf6c75bb06f641848f39d2418bc5a8f35616986276887675bd983	1415	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/SKIPN.s
STATE.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	33fb178e19f0303bda9591a5f9900c8de634e1d77f4265bed6cce27549fdefde	2750	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/STATE.f
TCTRL.c	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	fdfde0d05f270cfc18ac07ce945d8c2db5594509c0ff4dd02d2105fce6a878e6	1582	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/TCTRL.c
TCTRL.s	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	5bdb6344898990fe8d99a7067b406b798adc0de9a25413466380b47264534e2d	3420	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/TCTRL.s
TDPRED.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	918dc22d27c60bba7f336d092bc1d0a93f49f06a425f96a3b7c1aac044daf78a	894	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/TDPRED.f
WAIT5.f	f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4	560a4e1956b80270e6ed145e44aa691189cdcd6a01db378e2798f61a5cd759ed	762	public-domain	https://raw.githubusercontent.com/virtualagc/virtualagc/f5e749fa9e5b7b9ca65a859f8b4f1e7794107ad4/GeminiCatchUpandRendezvousProgram/WAIT5.f
```

## 6. Method note

Audit clone: $SCRATCH_ROOT/gemaudit (master e255b62). No code, data, or test
changes on this branch — docs-only memo, as the verdict requires.
