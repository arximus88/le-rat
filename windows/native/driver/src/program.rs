//! The on-disk object emitted by Rattle's standalone x86-64 linker.
//! Only the known runtime definitions can introduce operating-system calls.
use object::{
    Architecture, LittleEndian, Object, ObjectSection, ObjectSegment, ObjectSymbol, SegmentFlags,
    SymbolKind, read::elf::ElfFile64,
};
use std::collections::HashSet;

pub struct Area<'a> {
    pub start: u32,
    pub size: u32,
    pub data: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Start,
    Spawn,
    Runtime,
}

pub struct Routine {
    pub at: u32,
    pub size: u32,
    pub kind: Kind,
}

pub struct Program<'a> {
    pub areas: [Area<'a>; 3],
    pub entry: u32,
    pub inputs: u32,
    pub local_start: u32,
    pub local_size: u32,
    pub routines: Vec<Routine>,
}

type Result<T> = std::result::Result<T, String>;

fn word(n: u64) -> Result<u32> {
    if n >= 1 << 31 {
        return Err("program exceeds the x64 near address range".into());
    }
    Ok(n as u32)
}

fn areas<'a>(file: &ElfFile64<'a, LittleEndian>) -> Result<[Area<'a>; 3]> {
    if file.architecture() != Architecture::X86_64 || !file.is_little_endian() {
        return Err("expected x86-64 Rattle code".into());
    }
    let mut regions = Vec::new();
    let mut at = 0;
    for (index, segment) in file.segments().enumerate() {
        let SegmentFlags::Elf { p_flags } = segment.flags() else {
            return Err("unknown segment type".into());
        };
        let start = word(segment.address())?;
        let size = word(segment.size())?;
        let data = segment.data().map_err(|e| e.to_string())?;
        if [4, 5, 6].get(index) != Some(&p_flags)
            || start != at
            || start % 4096 != 0
            || size == 0
            || data.len() > size as usize
            || (index < 2 && data.len() != size as usize)
        {
            return Err(
                "need a standalone Rattle program with contiguous R, RX, RW regions".into(),
            );
        }
        at = word(segment.address() + segment.size())?;
        regions.push(Area { start, size, data });
    }
    let result: [Area; 3] = regions
        .try_into()
        .map_err(|_| "unexpected number of load regions")?;
    if result[0].size < 4096 {
        return Err("Rattle header page is missing".into());
    }
    Ok(result)
}

pub fn read(input: &[u8]) -> Result<Program<'_>> {
    let file = ElfFile64::<LittleEndian>::parse(input).map_err(|e| e.to_string())?;
    if file.section_by_name(".rattle.imports").is_some()
        || file.section_by_name(".interp").is_some()
    {
        return Err("hosted or foreign programs are not supported".into());
    }
    let areas = areas(&file)?;
    let entry = word(file.entry())?;
    let tls = file
        .section_by_name(".bss.thread")
        .ok_or("missing Rattle thread data")?;
    let local_start = word(tls.address())?;
    let local_size = word(tls.size())?;
    let mut inputs = None;
    let runtime: HashSet<_> = [
        "_start",
        "_spawn",
        "_wait",
        "_wake",
        "_map_pages",
        "_unmap_pages",
        "_remap_pages",
        "_report",
        "_panic",
        "_overflow",
    ]
    .into_iter()
    .chain(include_str!("../../build/driver/services.txt").lines())
    .collect();
    let mut names = HashSet::new();
    let mut routines = Vec::new();
    for symbol in file.symbols() {
        if symbol.is_undefined() || symbol.size() == 0 {
            continue;
        }
        let name = symbol.name().map_err(|e| e.to_string())?;
        if name == "_input_bounds" {
            if inputs.is_some() || symbol.size() != 48 || symbol.kind() != SymbolKind::Data {
                return Err("invalid Rattle input block".into());
            }
            inputs = Some(word(symbol.address())?);
            continue;
        }
        if symbol.kind() != SymbolKind::Text {
            continue;
        }
        if name.starts_with("rattle_shim_") || name == "_hosted_main" {
            return Err("this program requires a separate foreign runtime".into());
        }
        let at = word(symbol.address())?;
        let size = word(symbol.size())?;
        let code = &areas[1];
        if at < code.start || size > code.size || at - code.start > code.size - size {
            return Err(format!("symbol {name} is outside the program text"));
        }
        if !runtime.contains(name) {
            // Ordinary generated code must go through a named runtime operation.
            // An opcode inside a literal doesn't count as an instruction.
            let begin = (at - code.start) as usize;
            let part = &code.data[begin..begin + size as usize];
            if part.windows(2).any(|s| s == [15, 5]) && name != "_ignore_action" {
                use iced_x86::{Decoder, DecoderOptions, Mnemonic};
                if Decoder::new(64, part, DecoderOptions::NONE)
                    .into_iter()
                    .any(|i| i.mnemonic() == Mnemonic::Syscall)
                {
                    return Err(format!("unsupported OS operation in {name}"));
                }
            }
            continue;
        }
        if !names.insert(name) {
            return Err(format!("duplicate runtime symbol {name}"));
        }
        let kind = match name {
            "_start" => Kind::Start,
            "_spawn" => Kind::Spawn,
            _ => Kind::Runtime,
        };
        routines.push(Routine { at, size, kind });
    }
    let inputs = inputs.ok_or("no Rattle _input_bounds in object")?;
    let program = Program {
        areas,
        entry,
        inputs,
        local_start,
        local_size,
        routines,
    };
    program.validate()?;
    Ok(program)
}

impl Program<'_> {
    fn validate(&self) -> Result<()> {
        let [_, text, data] = &self.areas;
        let end = data.start + data.size;
        if self.inputs < data.start
            || self.inputs + 48 > end
            || self.local_start < data.start
            || self.local_start + self.local_size > end
        {
            return Err("input or thread data is outside the writable region".into());
        }
        let mut seen_start = false;
        let mut intervals = Vec::new();
        for f in &self.routines {
            if f.at < text.start || f.at + f.size > text.start + text.size {
                return Err("runtime definition outside text".into());
            }
            if f.kind == Kind::Start {
                if seen_start || f.at != self.entry {
                    return Err("mismatched Rattle entry".into());
                }
                seen_start = true;
            }
            intervals.push((f.at, f.at + f.size));
        }
        intervals.sort_unstable();
        if !seen_start || intervals.windows(2).any(|w| w[0].1 > w[1].0) {
            return Err("missing entry or overlapping runtime code".into());
        }
        Ok(())
    }
}

// Reference compiler fixture only. The stage 1 image predates .symtab and
// carries its trusted build-time layout in the assemble.py output directory.
#[cfg(test)]
pub fn reference<'a>(input: &'a [u8], table: &str) -> Result<Program<'a>> {
    let file = ElfFile64::<LittleEndian>::parse(input).map_err(|e| e.to_string())?;
    let areas = areas(&file)?;
    let entry = word(file.entry())?;
    let mut routines = Vec::new();
    let mut inputs = 0;
    for line in table.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let at = fields[0].parse().unwrap();
        let size = fields[1].parse().unwrap();
        match fields[3] {
            "static_item 2001" => inputs = at,
            "routine_item R.IgnoreAction" => (),
            item if item.starts_with("routine_item ") && fields[2] == "code" => {
                let kind = match item {
                    "routine_item R.Start" => Kind::Start,
                    "routine_item R.Spawn" => Kind::Spawn,
                    _ => Kind::Runtime,
                };
                routines.push(Routine { at, size, kind });
            }
            _ => (),
        }
    }
    let local_start = areas[2].start + areas[2].size;
    let result = Program {
        areas,
        entry,
        inputs,
        local_start,
        local_size: 0,
        routines,
    };
    result.validate()?;
    Ok(result)
}
