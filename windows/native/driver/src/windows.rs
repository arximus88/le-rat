//! Static PE32+ output for standalone, unproved Rattle applications.
//!
//! The read-only prefix is this tool's own Win32 runtime, produced by
//! build_driver.py with MSVC. Its CRT, import directory, unwind records and
//! relocation table are complete. Rattle has three contiguous PIC regions
//! and initializes its own pointers. Only relative branches connect its
//! runtime procedures to Windows. No generated code is run by this tool.

use crate::program::{Kind, Program};
use iced_x86::{Decoder, DecoderOptions, Instruction, Mnemonic as Op, OpKind, Register as R};
use std::{fs, io::Write, path::Path};

const PREFIX: &[u8] = include_bytes!("../../build/driver/runtime.bin");
const ANCHOR: &[u8] = b"RATTLE-WIN64-V02";
const PAGE: u32 = 4096;
const RO: u32 = 0x4000_0040;
const RX: u32 = 0x6000_0020;
const RW: u32 = 0xc000_0040;
type Result<T> = std::result::Result<T, String>;

fn aligned(n: u32) -> Result<u32> {
    n.checked_next_multiple_of(PAGE)
        .ok_or_else(|| "PE exceeds the address range".to_string())
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put32(bytes: &mut [u8], at: usize, n: u32) {
    bytes[at..at + 4].copy_from_slice(&n.to_le_bytes());
}

fn add32(bytes: &mut [u8], at: usize, n: u32) -> Result<()> {
    let total = u32_at(bytes, at)
        .checked_add(n)
        .ok_or("section size overflow")?;
    put32(bytes, at, total);
    Ok(())
}

fn distance(from: u32, to: u32) -> Result<[u8; 4]> {
    i32::try_from(i64::from(to) - i64::from(from))
        .map(i32::to_le_bytes)
        .map_err(|_| "call exceeds the x64 near-branch range".to_string())
}

fn branch(code: &mut [u8], at: u32, to: u32) -> Result<()> {
    if code.len() < 5 {
        return Err("truncated Rattle runtime call".into());
    }
    code.fill(0x90);
    code[0] = 0xe9;
    code[1..5].copy_from_slice(&distance(at + 5, to)?);
    Ok(())
}

fn record_settings(code: &[Instruction]) -> Option<u32> {
    code.windows(6).find_map(|w| {
        if w[0].mnemonic() != Op::Lea
            || w[0].op0_register() != R::RDI
            || !w[0].is_ip_rel_memory_operand()
            || w[1].mnemonic() != Op::Lea
            || w[1].op0_register() != R::RAX
            || w[1].memory_base() != R::RDI
            || w[1].memory_displacement64() != 128
            || w[2].mnemonic() != Op::Mov
            || !matches!(w[2].op0_register(), R::ECX | R::RCX)
        {
            return None;
        }
        for (i, reg) in [R::RAX, R::RCX, R::R12].into_iter().enumerate() {
            let mov = w[3 + i];
            if mov.mnemonic() != Op::Mov
                || mov.memory_base() != R::RDI
                || mov.memory_displacement64() != i as u64 * 8
                || mov.op1_register() != reg
            {
                return None;
            }
        }
        Some(w[0].ip32())
    })
}

// The size that `--stack-size` sets is the only constant that the entry puts
// in r13, the default for a stack that no limit gives a size.
fn stack_size(code: &[Instruction]) -> Option<u64> {
    let mut constants = code.iter().filter(|i| {
        i.mnemonic() == Op::Mov
            && matches!(i.op0_register(), R::R13 | R::R13D)
            && matches!(
                i.op1_kind(),
                OpKind::Immediate32 | OpKind::Immediate64 | OpKind::Immediate32to64
            )
    });
    let size = constants.next()?.immediate(1);
    (size > 0 && constants.next().is_none()).then_some(size)
}

struct Bindings {
    base: u32,
    spawn: u32,
    dispatch: u32,
    start: u32,
    stack: u64,
    glue: Vec<u8>,
}

impl Bindings {
    // A jump preserves live data below rsp. The native assembly bridge saves
    // the complete register set and returns to the label carried in r11.
    fn service(&mut self, number: u32, continuation: u32) -> Result<u32> {
        let address = self
            .start
            .checked_add(self.glue.len() as u32)
            .ok_or("too many runtime calls")?;
        self.glue.push(0xb8); // mov eax, operation
        self.glue.extend_from_slice(&number.to_le_bytes());
        self.glue.extend_from_slice(&[0x4c, 0x8d, 0x1d]); // lea r11, continuation
        self.glue
            .extend_from_slice(&distance(address + 12, continuation)?);
        self.glue.push(0xe9);
        self.glue
            .extend_from_slice(&distance(address + 17, self.dispatch)?);
        Ok(address)
    }

    fn bind(&mut self, program: &Program<'_>, text: &mut [u8]) -> Result<u32> {
        let mut entry = None;
        for f in &program.routines {
            let at = (f.at - program.areas[1].start) as usize;
            let part = &mut text[at..at + f.size as usize];
            if f.kind == Kind::Spawn {
                branch(part, self.base + f.at, self.spawn)?;
                continue;
            }
            let instructions: Vec<_> =
                Decoder::with_ip(64, part, f.at.into(), DecoderOptions::NONE)
                    .into_iter()
                    .collect();
            if instructions.iter().any(|i| i.is_invalid()) {
                return Err(format!("invalid runtime procedure at {:#x}", f.at));
            }
            let low = if f.kind == Kind::Start {
                let settings =
                    record_settings(&instructions).ok_or("unrecognized Rattle entry sequence")?;
                self.stack = stack_size(&instructions).ok_or("unrecognized Rattle stack size")?;
                part[..(settings - f.at) as usize].fill(0x90);
                entry = Some(self.base + settings);
                settings
            } else {
                f.at
            };
            for (i, ins) in instructions.iter().enumerate() {
                if ins.ip32() < low || ins.mnemonic() != Op::Syscall {
                    continue;
                }
                let op = i
                    .checked_sub(1)
                    .map(|idx| &instructions[idx])
                    .ok_or("missing operation number")?;
                if op.code() != iced_x86::Code::Mov_r32_imm32
                    || op.op0_register() != R::EAX
                    || op.ip32() < low
                    || op.immediate32() > 65535
                {
                    return Err(format!(
                        "unsupported runtime operation at {:#x}",
                        ins.ip32()
                    ));
                }
                let after = ins.next_ip32();
                let gate = self.service(op.immediate32(), self.base + after)?;
                branch(
                    &mut part[(op.ip32() - f.at) as usize..(after - f.at) as usize],
                    self.base + op.ip32(),
                    gate,
                )?;
            }
        }
        if self.glue.is_empty() {
            return Err("the runtime declares no operations".into());
        }
        entry.ok_or_else(|| "Rattle entry missing".into())
    }
}

struct Image {
    bytes: Vec<u8>,
    opt: usize,
    next_header: usize,
    sections: u16,
    next_address: u32,
}

impl Image {
    fn begin() -> Result<Self> {
        let nt = u32_at(PREFIX, 0x3c) as usize;
        let opt = nt + 24;
        let sections = u16_at(PREFIX, nt + 6);
        let next_header = opt + u16_at(PREFIX, nt + 20) as usize + 40 * usize::from(sections);
        let next_address = u32_at(PREFIX, opt + 56);
        if &PREFIX[nt..nt + 4] != b"PE\0\0"
            || u16_at(PREFIX, nt + 4) != 0x8664
            || u16_at(PREFIX, opt) != 0x20b
            || u32_at(PREFIX, opt + 32) != PAGE
            || u32_at(PREFIX, opt + 36) != PAGE
            || u32_at(PREFIX, opt + 60) < (next_header + 160) as u32
            || next_address % PAGE != 0
            || PREFIX.len() % PAGE as usize != 0
            || PREFIX[next_header..next_header + 160]
                .iter()
                .any(|b| *b != 0)
        {
            return Err("unexpected layout of the built-in Windows runtime".into());
        }
        Ok(Self {
            bytes: PREFIX.to_vec(),
            opt,
            next_header,
            sections,
            next_address,
        })
    }

    fn append(
        &mut self,
        name: &[u8],
        data: &[u8],
        address: u32,
        size: u32,
        flags: u32,
    ) -> Result<()> {
        if self.next_address != address || data.len() > size as usize {
            return Err("invalid Rattle segment layout".into());
        }
        let raw = aligned(data.len() as u32)?;
        let start = u32::try_from(self.bytes.len()).map_err(|_| "output exceeds four GiB")?;
        let at = self.next_header;
        self.bytes[at..at + name.len()].copy_from_slice(name);
        put32(&mut self.bytes, at + 8, size);
        put32(&mut self.bytes, at + 12, address);
        put32(&mut self.bytes, at + 16, raw);
        put32(&mut self.bytes, at + 20, if raw == 0 { 0 } else { start });
        put32(&mut self.bytes, at + 36, flags);
        add32(
            &mut self.bytes,
            self.opt + if flags == RX { 4 } else { 8 },
            raw,
        )?;
        add32(&mut self.bytes, self.opt + 12, size.saturating_sub(raw))?;
        self.bytes.extend_from_slice(data);
        self.bytes.resize(start as usize + raw as usize, 0);
        self.next_header += 40;
        self.sections += 1;
        self.next_address = aligned(
            address
                .checked_add(size)
                .ok_or("section address overflow")?,
        )?;
        Ok(())
    }

    fn finish(mut self) -> Vec<u8> {
        self.bytes[self.opt - 18..self.opt - 16].copy_from_slice(&self.sections.to_le_bytes());
        put32(&mut self.bytes, self.opt + 56, self.next_address);
        self.bytes
    }
}

pub fn emit(program: &Program<'_>) -> Result<Vec<u8>> {
    let mut image = Image::begin()?;
    let meta = PREFIX
        .windows(ANCHOR.len())
        .position(|w| w == ANCHOR)
        .ok_or("missing Win32 runtime layout record")?
        + ANCHOR.len();
    let base = image.next_address;
    let [ro, code, data] = &program.areas;
    let start = aligned(base + data.start + data.size)?;
    let mut bindings = Bindings {
        base,
        start,
        dispatch: u32_at(PREFIX, meta),
        spawn: u32_at(PREFIX, meta + 4),
        stack: 0,
        glue: Vec::new(),
    };
    let mut text = code.data.to_vec();
    let entry = bindings.bind(program, &mut text)?;
    put32(&mut image.bytes, meta + 8, entry);
    put32(&mut image.bytes, meta + 12, base + program.inputs);
    // The layout record reserves two little-endian u64 values with zero high halves.
    put32(&mut image.bytes, meta + 16, base + program.local_start);
    put32(&mut image.bytes, meta + 24, program.local_size);
    image.bytes[meta + 32..meta + 40].copy_from_slice(&bindings.stack.to_le_bytes());
    let prefix = image.bytes.len();
    image.append(b".rtro", ro.data, base, ro.size, RO)?;
    image.bytes[prefix..prefix + PAGE as usize].fill(0);
    image.append(b".rttx", &text, base + code.start, code.size, RX)?;
    image.append(b".rtrw", data.data, base + data.start, data.size, RW)?;
    image.append(
        b".rtcall",
        &bindings.glue,
        start,
        bindings.glue.len() as u32,
        RX,
    )?;
    Ok(image.finish())
}

pub fn write_result(bytes: &[u8], path: &Path) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(bytes)
        .and_then(|()| file.flush())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program;
    use std::process::Command;

    #[test]
    fn standalone_reference_programs() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../build/fixtures");
        for (name, message, status) in [
            ("tiny", "", 42),
            ("hello", "Hello from Rattle on Windows!\n", 30),
            ("threads", "Rattle worker\n", 14),
            ("arguments", "Київ β\r\n", 13),
        ] {
            let dir = root.join(name);
            let input = fs::read(dir.join("program.elf")).unwrap();
            let layout = fs::read_to_string(dir.join("layout.tsv")).unwrap();
            let program = program::reference(&input, &layout).unwrap();
            let image = emit(&program).unwrap();
            assert_eq!(image, emit(&program).unwrap());
            // Only the metadata is different in this copy. Exercise the
            // normal .symtab path as well as the stage 0 fixture reader.
            let object = fs::read(dir.join("symbols.link")).unwrap();
            let compiled = program::read(&object).unwrap();
            assert_eq!(image, emit(&compiled).unwrap(), "{name}");
            let out = dir.join(format!("native-test-{}.exe", std::process::id()));
            write_result(&image, &out).unwrap();
            let mut command = Command::new(&out);
            let text = dir.join("Київ β.txt");
            if name == "arguments" {
                write_result(message.as_bytes(), &text).unwrap();
                command.current_dir(&dir).arg(text.file_name().unwrap());
            }
            let result = command.output().unwrap();
            fs::remove_file(out).unwrap();
            if name == "arguments" {
                fs::remove_file(text).unwrap();
            }
            assert_eq!(result.status.code(), Some(status), "{name}: {result:?}");
            assert_eq!(result.stdout, message.as_bytes());
            assert!(result.stderr.is_empty());
        }
    }

    #[test]
    fn standalone_target_rejects_non_rattle_files() {
        assert!(program::read(PREFIX).is_err());
        assert!(program::read(b"ELF").is_err());
    }
}
