//! Port of main.c's multi-unit linking support reachable before the
//! executor: load_unit(), find_leading_def(), find_primary_unit(),
//! symtab_name_for_index(). The COMPOOL/FUNCTION/PROCEDURE wiring and
//! seeding live in run_linked_units() AFTER its disasm-and-exit branch
//! and are executor-tier (H3) territory.

use crate::companion::{self, UnitMode};
use yashuttle_halmat_loader::{halmat::HalmatProgram, literal::HalmatLiteralTable, loader, symtab::Symtab, symtab};

const OP_MDEF_CONST: u16 = 0x02B;
const OP_CDEF_CONST: u16 = 0x02F;
const OP_FDEF_CONST: u16 = 0x02C;
const OP_PDEF_CONST: u16 = 0x02D;

pub struct Unit {
    pub dir: String,
    pub prog: HalmatProgram,
    pub literals: Option<HalmatLiteralTable>,
    pub symtab: Option<Symtab>,
}

/// Stock load_unit(): load the mode's halmat image plus litfile/mem
/// companions (failure = error), and the COMMON*.out symtab IF present
/// (a failed/absent symtab stays silent, have_symtab just tracks it).
pub fn load_unit(dir: &str, mode: UnitMode) -> Result<Unit, String> {
    let halmat_path = format!("{}/{}", dir, companion::halmat_name(mode));
    let prog = loader::halmat_load(&halmat_path)?;

    let (lit_cands, mem_cands) = (companion::lit_candidates(mode), companion::mem_candidates(mode));
    let lit_buf = companion::find_companion(&halmat_path, lit_cands, 1024);
    let mut literals = None;
    if let Some(lit_path) = &lit_buf {
        let mem_buf = companion::find_companion(&halmat_path, mem_cands, 1024);
        literals = Some(
            yashuttle_halmat_loader::literal::halmat_literal_load(lit_path, mem_buf.as_deref())
                .map_err(|e| e)?,
        );
    }

    let mut symtab_opt = None;
    if let Some(sym_name) = companion::sym_name(mode) {
        let sym_path = format!("{dir}/{sym_name}");
        if companion::file_exists(&sym_path) {
            // stock: have_symtab = halmat_symtab_load(...) — errors are
            // silently swallowed into the bool
            symtab_opt = symtab::halmat_symtab_load(&sym_path).ok();
        }
    }

    Ok(Unit { dir: dir.to_string(), prog, literals, symtab: symtab_opt })
}

/// Stock find_leading_def(): first instruction in the first 5 that is an
/// MDEF/CDEF/FDEF/PDEF with >=1 operand.
pub fn find_leading_def(prog: &HalmatProgram) -> Option<(u16, u16)> {
    for ins in prog.instrs.iter().take(5) {
        let op = ins.opcode;
        if (op == OP_MDEF_CONST || op == OP_CDEF_CONST || op == OP_FDEF_CONST || op == OP_PDEF_CONST)
            && ins.operand_count >= 1
        {
            return Some((op, ins.operands[0].data));
        }
    }
    None
}

/// Stock find_primary_unit(): the executing PROGRAM (MDEF-headed) unit
/// via --entry's directory-label match, or the sole MDEF-headed unit.
pub fn find_primary_unit(
    units: &[Unit],
    entry_dir: Option<&str>,
) -> Result<usize, String> {
    let mut primary: i64 = -1;
    for (i, u) in units.iter().enumerate() {
        let def = find_leading_def(&u.prog);
        match entry_dir {
            Some(ed) => {
                if u.dir == ed {
                    primary = i as i64;
                }
            }
            None => {
                if let Some((op, _)) = def {
                    if op == OP_MDEF_CONST {
                        if primary != -1 {
                            return Err(format!(
                                "multiple PROGRAM units found ({} and {}); use --entry to select one",
                                units[primary as usize].dir,
                                u.dir
                            ));
                        }
                        primary = i as i64;
                    }
                }
            }
        }
    }
    if primary == -1 {
        return Err("no PROGRAM unit found (or --entry didn't match any @list directory)".into());
    }
    Ok(primary as usize)
}

/// Stock symtab_name_for_index().
pub fn symtab_name_for_index<'a>(t: &'a Symtab, index: usize) -> Option<&'a [u8]> {
    t.entries.iter().find(|e| e.index == index).map(|e| e.name.as_slice())
}
