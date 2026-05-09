use bitflags::bitflags;
use crate::snes::Snes;
use i24::{U24, u24};

// Address resolution returns the effective address OR an immediate value
enum Operand {
    Address(u32),
    Immediate(u16),  // for immediate mode, no address needed
}

bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Flags: u8 {
        const C = 0x01;  // Carry
        const Z = 0x02;  // Zero
        const I = 0x04;  // IRQ disable
        const D = 0x08;  // Decimal mode
        const X = 0x10;  // Index width (0=16, 1=8)
        const B = 0x10;  // Break (emulation mode, same bit as X)
        const M = 0x20;  // Accumulator width (0=16, 1=8)
        const V = 0x40;  // Overflow
        const N = 0x80;  // Negative
    }
}

#[derive(Clone, Debug, Default)]
pub struct Registers {
    pub a: u16,   // Accumulator
    pub x: u16,   // index (high byte forced 0 when X flag set)
    pub y: u16,   // index (high byte forced 0 when X flag set)
    pub sp: u16,  // stack pointer (high byte forced $01 in emulation mode)
    pub dp: u16,   // direct page register
    pub dbr: u8, // data bank register
    pub pbr: u8, // program bank register
    pub pc: u16,  // program counter
}

impl Registers {
    /// Low byte of accumulator.
    pub fn al(&self) -> u8 { (self.a & 0xFF) as u8 }
    /// High byte of accumulator (B register in emulation mode).
    pub fn ah(&self) -> u8 { (self.a >> 8) as u8 }

    pub fn set_al(&mut self, v: u8) {
        self.a = (self.a & 0xFF00) | v as u16;
    }

    /// Effective X value: 8-bit if X flag set, 16-bit otherwise.
    pub fn x_eff(&self, p: Flags) -> u16 {
        if p.contains(Flags::X) { self.x & 0xFF } else { self.x }
    }

    /// Effective Y value.
    pub fn y_eff(&self, p: Flags) -> u16 {
        if p.contains(Flags::X) { self.y & 0xFF } else { self.y }
    }

    /// Full 24-bit PC address.
    pub fn pc24(&self) -> u32 {
        (self.pbr as u32) << 16 | self.pc as u32
    }

    /// Full 24-bit data address (bank + 16-bit offset).
    pub fn data_addr(&self, offset: u16) -> u32 {
        (self.dbr as u32) << 16 | offset as u32
    }
}

pub struct Cpu {
    pub regs: Registers,
    pub p: Flags,

    /// True = emulation mode (power-on default, 6502 compatible).
    pub emulation: bool,

    /// Pending interrupt flags (set by PPU/IO; consumed by cpu_step).
    pub pending_nmi: bool,
    pub pending_irq: bool,

    /// True = run reset vector next execute()
    pub reset_vector_pending: bool,

    /// Master-cycle accumulator for the current instruction.
    pub cycles: u64,

    /// Fractional SPC700 cycle accumulator (numerator in fixed-point).
    pub apu_frac: u64,
}

impl Cpu {
    pub fn new() -> Self {
        Self {
            regs: Registers::default(),
            p: Flags::empty(),
            emulation: true,
            pending_nmi: false,
            pending_irq: false,
            cycles: 0,
            apu_frac: 0,
            reset_vector_pending: true, // will be handled on first execute()
        }
    }

    // -------------------------------------------------------------------------
    // Interrupt entry (called from Snes — return value is master cycles used)
    // -------------------------------------------------------------------------

    pub fn trigger_nmi(&mut self, snes: &mut Snes) -> u64 {
        self.cycles = 0;
        if !self.emulation {
            self.push_byte(snes, self.regs.pbr);
            self.cycles += 1;
        }
        self.push_word(snes, self.regs.pc);
        self.push_byte(snes, self.p.bits());
        self.p.insert(Flags::I);
        self.p.remove(Flags::D);
        self.regs.pbr = 0;
        let vector = if self.emulation { 0xFFFA } else { 0xFFEA };
        self.regs.pc = snes.cpu_read16(vector);
        self.cycles += if self.emulation { 7 } else { 8 };
        self.cycles
    }

    pub fn trigger_irq(&mut self, snes: &mut Snes) -> u64 {
        self.cycles = 0;
        if !self.emulation {
            self.push_byte(snes, self.regs.pbr);
            self.cycles += 1;
        }
        self.push_word(snes, self.regs.pc);
        self.push_byte(snes, self.p.bits());
        self.p.insert(Flags::I);
        self.p.remove(Flags::D);
        self.regs.pbr = 0;
        let vector = if self.emulation { 0xFFFE } else { 0xFFEE };
        self.regs.pc = snes.cpu_read16(vector);
        self.cycles += if self.emulation { 7 } else { 8 };
        self.cycles
    }

    // -------------------------------------------------------------------------
    // Opcode execution (stub — implement in cpu/instructions.rs)
    // -------------------------------------------------------------------------

    pub fn execute(&mut self, snes: &mut Snes) -> u64 {
        self.cycles = 0;
        let opcode = self.fetch_byte(snes);
        self.dispatch(snes, opcode);
        // Each master cycle = PPU_DOT_CLOCKS (4) in the scheduler
        self.cycles * crate::constants::PPU_DOT_CLOCKS
    }

    fn dispatch(&mut self, snes: &mut Snes, opcode: u8) {
        match opcode {
            0xEA => { self.cycles += 2; } // NOP
            // TODO: implement all 256 opcodes
            _ => {
                // Treat unknown opcodes as 2-cycle NOPs for now
                self.cycles += 2;
            }
        }
    }

    // -------------------------------------------------------------------------
    // Bus access helpers (add cycles as per 65816 bus timing)
    // -------------------------------------------------------------------------

    pub fn fetch_byte(&mut self, snes: &mut Snes) -> u8 {
        let val = snes.cpu_read(self.regs.pc24());
        self.regs.pc = self.regs.pc.wrapping_add(1);
        self.cycles += 1;
        val
    }

    pub fn fetch_word(&mut self, snes: &mut Snes) -> u16 {
        let lo = self.fetch_byte(snes) as u16;
        let hi = self.fetch_byte(snes) as u16;
        lo | (hi << 8)
    }

    pub fn read_byte(&mut self, snes: &mut Snes, addr: u32) -> u8 {
        let val = snes.cpu_read(addr);
        self.cycles += 1;
        val
    }

    pub fn read_word(&mut self, snes: &mut Snes, addr: u32) -> u16 {
        let lo = self.read_byte(snes, addr) as u16;
        let hi = self.read_byte(snes, addr.wrapping_add(1)) as u16;
        lo | (hi << 8)
    }

    pub fn write_byte(&mut self, snes: &mut Snes, addr: u32, val: u8) {
        snes.cpu_write(addr, val);
        self.cycles += 1;
    }

    pub fn write_word(&mut self, snes: &mut Snes, addr: u32, val: u16) {
        self.write_byte(snes, addr, (val & 0xFF) as u8);
        self.write_byte(snes, addr.wrapping_add(1), (val >> 8) as u8);
    }

    // -------------------------------------------------------------------------
    // Stack helpers
    // -------------------------------------------------------------------------

    pub fn push_byte(&mut self, snes: &mut Snes, val: u8) {
        snes.cpu_write(self.regs.sp as u32, val);
        self.regs.sp = if self.emulation {
            // Emulation: SP wraps within page $01
            0x0100 | (self.regs.sp.wrapping_sub(1) & 0xFF)
        } else {
            self.regs.sp.wrapping_sub(1)
        };
        self.cycles += 1;
    }

    pub fn push_word(&mut self, snes: &mut Snes, val: u16) {
        self.push_byte(snes, (val >> 8) as u8);
        self.push_byte(snes, (val & 0xFF) as u8);
    }

    pub fn pull_byte(&mut self, snes: &mut Snes) -> u8 {
        self.regs.sp = if self.emulation {
            0x0100 | (self.regs.sp.wrapping_add(1) & 0xFF)
        } else {
            self.regs.sp.wrapping_add(1)
        };
        let val = snes.cpu_read(self.regs.sp as u32);
        self.cycles += 1;
        val
    }

    pub fn pull_word(&mut self, snes: &mut Snes) -> u16 {
        let lo = self.pull_byte(snes) as u16;
        let hi = self.pull_byte(snes) as u16;
        lo | (hi << 8)
    }

    // -------------------------------------------------------------------------
    // Flag helpers
    // -------------------------------------------------------------------------

    pub fn set_nz8(&mut self, val: u8) {
        self.p.set(Flags::N, val & 0x80 != 0);
        self.p.set(Flags::Z, val == 0);
    }

    pub fn set_nz16(&mut self, val: u16) {
        self.p.set(Flags::N, val & 0x8000 != 0);
        self.p.set(Flags::Z, val == 0);
    }

    // -------------------------------------------------------------------------
    // Cycle penalties
    // -------------------------------------------------------------------------

    /// +1 cycle if M flag clear (16-bit accumulator).
    pub fn penalty_m(&mut self) {
        if !self.p.contains(Flags::M) { self.cycles += 1; }
    }

    /// +1 cycle if X flag clear (16-bit index registers).
    pub fn penalty_x(&mut self) {
        if !self.p.contains(Flags::X) { self.cycles += 1; }
    }

    /// +1 cycle if direct page low byte (D & 0xFF) is non-zero.
    pub fn penalty_dl(&mut self) {
        if self.regs.dp & 0xFF != 0 { self.cycles += 1; }
    }

    /// +1 cycle if index crosses a page boundary (emulation mode only).
    pub fn penalty_page_cross(&mut self, base: u16, effective: u16) {
        if self.emulation && (base & 0xFF00 != effective & 0xFF00) {
            self.cycles += 1;
        }
    }
}

// -----------------------------------------------------------------------------
// ALU helpers (free functions — no CPU state needed)
// -----------------------------------------------------------------------------

enum FlagEffects {
    None,
    Nvcz {n: bool, v: bool, c: bool, z: bool},
    Nz {n: bool, z: bool},
    Nzc {n: bool, z: bool, c: bool},
    Nvz{ n: bool, v: bool, z: Option<bool>},
    Z {z: bool},
}

// -----------------------------------------------------------------------------
// Arithmetic instructions
// -----------------------------------------------------------------------------

/// 8-bit binary ADC. Flags: nvzc
#[inline]
pub fn adc8(a: u8, b: u8, c: bool) -> (u8, FlagEffects) {
    let r = a as u16 + b as u16 + c as u16;
    let n = r % 0x80 == 1;
    let v = (!(a ^ b) & (a ^ r as u8)) & 0x80 != 0;
    let c = r > 0xFF;
    let z = r == 0;
    (r as u8, FlagEffects::Nvcz{n, v, c, z})
}

/// 16-bit binary ADC. Returns (result, carry, overflow).
#[inline]
pub fn adc16(a: u16, b: u16, c: bool) -> (u16, FlagEffects) {
    let r = a as u32 + b as u32 + c as u32;
    let n = r % 0x8000 == 0;
    let c = r > 0xFFFF;
    let v = (!(a ^ b) & (a ^ r as u16)) & 0x8000 != 0;
    let z = r == 0;
    (r as u16, FlagEffects::Nvcz {n, v, c, z})
}

/// SBC is ADC with the operand inverted (borrow = inverted carry).
#[inline]
pub fn sbc8(a: u8, b: u8, c: bool) -> (u8, FlagEffects) {
    adc8(a, !b, c)
}
#[inline]
pub fn sbc16(a: u16, b: u16, c: bool) -> (u16, FlagEffects) {
    adc16(a, !b, c)
}

/// 8-bit BCD ADC. N and V reflect the binary result (65816 behaviour).
#[inline]
pub fn adc8_bcd(a: u8, b: u8, c: bool) -> (u8, FlagEffects) {
    let (bin, flags) = adc8(a, b, c);
    let mut lo = (a & 0x0F) + (b & 0x0F) + c as u8;
    if lo > 9 { lo += 6; }
    let mut hi = (a >> 4) + (b >> 4) + (lo > 0x0F) as u8;
    let carry = hi > 9;
    if hi > 9 { hi += 6; }
    let result = ((hi & 0x0F) << 4) | (lo & 0x0F);
    // N and V come from binary result on 65816
    if let FlagEffects::Nvcz {n, v, c , z } = flags {
        _ = c;
        return (result, FlagEffects::Nvcz {n, v, c: carry, z})
    }
    unreachable!("adc8_bcd: Expected adc8 flags to be FlagEffects::Nvcz, got {:?}", flags)
}

#[inline]
pub fn sbc8_bcd(a: u8, b: u8, c: bool) -> (u8, FlagEffects) {
    adc8_bcd(a, !b, c)
}

// -----------------------------------------------------------------------------
// Logical instructions
// -----------------------------------------------------------------------------

#[inline]
pub fn and8(a: u8, b: u8) -> (u8, FlagEffects) {
    let r = a & b;
    let n = r & 0x80 != 0;
    let z = r == 0;
    (r, FlagEffects::Nz{n, z})
}

#[inline]
pub fn and16(a: u16, b: u16) -> (u16, FlagEffects) {
    let r = a & b;
    let n = r & 0x8000 != 0;
    let z = r == 0;
    (r, FlagEffects::Nz { n, z })
}

#[inline]
pub fn eor8(a: u8, b: u8) -> (u8, FlagEffects) {
    let r = a ^ b;
    let n = r & 0x80 != 0;
    let z = r == 0;
    (r, FlagEffects::Nz { n, z })
}

#[inline]
pub fn eor16(a: u16, b: u16) -> (u16, FlagEffects) {
    let r = a ^ b;
    let n = r & 0x8000 != 0;
    let z = r == 0;
    (r, FlagEffects::Nz { n, z })
}

#[inline]
pub fn ora8(a: u8, b: u8) -> (u8, FlagEffects) {
    let r = a | b;
    let n = r & 0x80 != 0;
    let z = r == 0;
    (r, FlagEffects::Nz { n, z })
}

#[inline]
pub fn ora16(a: u16, b: u16) -> (u16, FlagEffects) {
    let r = a | b;
    let n = r & 0x8000 != 0;
    let z = r == 0;
    (r, FlagEffects::Nz { n, z })
}

#[inline]
pub fn tsb8(a: u8, b: u8) -> (u8, FlagEffects) {
    let r = b | a;
    let z = r == 0;
    (r, FlagEffects::Z { z })
}

#[inline]
pub fn tsb16(a: u16, b: u16) -> (u16, FlagEffects) {
    let r = b | a;
    let z = r == 0;
    (r, FlagEffects::Z { z })
}

#[inline]
pub fn trb8(a: u8, b: u8) -> (u8, FlagEffects) {
    let r = b | !a;
    let z = r == 0;
    (r, FlagEffects::Z { z })
}

#[inline]
pub fn trb16(a: u16, b: u16) -> (u16, FlagEffects) {
    let r = b | !a;
    let z = r == 0;
    (r, FlagEffects::Z { z })
}

// -----------------------------------------------------------------------------
// Shift instructions
// -----------------------------------------------------------------------------

#[inline]
pub fn asl8(a: u8, b: u8) -> (u8, FlagEffects) {
    let r = a << b;
    let n = r & 0x80 != 0;
    let z = r == 0;
    let c = a & 0x80 != 0;
    (r, FlagEffects::Nzc { n, z, c })
}

#[inline]
pub fn asl16(a: u16, b: u16) -> (u16, FlagEffects) {
    let r = a << b;
    let n = r & 0x8000 != 0;
    let z = r == 0;
    let c = a & 0x8000 != 0;
    (r, FlagEffects::Nzc { n, z, c })
}

#[inline]
pub fn lsr8(a: u8, b: u8) -> (u8, FlagEffects) {
    let r = a >> b;
    let n = r & 0x80 != 0;
    let z = r == 0;
    let c = a & 0x80 == 0;
    (r, FlagEffects::Nzc { n, z, c })
}

#[inline]
pub fn lsr16(a: u16, b: u16) -> (u16, FlagEffects) {
    let r = a >> b;
    let n = false;
    let z = r == 0;
    let c = a & 0x0001 == 0;
    (r, FlagEffects::Nzc { n, z, c })
}

#[inline]
pub fn rol8(a: u8, b: u8) -> (u8, FlagEffects) {
    let temp = a >> (8 - b);
    let r = (a << b) | temp;
    let n = r & 0x80 != 0;
    let z = r == 0;
    let c = a & 0x80 == 0;
    (r, FlagEffects::Nzc { n, z, c })
}

#[inline]
pub fn rol16(a: u16, b: u16) -> (u16, FlagEffects) {
    let temp = a >> (16 - b);
    let r = (a << b) | temp;
    let n = r & 0x8000 != 0;
    let z = r == 0;
    let c = a & 0x8000 == 0;
    (r, FlagEffects::Nzc { n, z, c })
}

#[inline]
pub fn ror8(a: u8, b: u8) -> (u8, FlagEffects) {
    let temp = a << (8 - b);
    let r = (a >> b) | temp;
    let n = r & 0x80 != 0;
    let z = r == 0;
    let c = a & 0x80 == 0;
    (r, FlagEffects::Nzc { n, z, c })
}

#[inline]
pub fn ror16(a: u16, b: u16) -> (u16, FlagEffects) {
    let temp = a << (16 - b);
    let r = (a >> b) | temp;
    let n = r & 0x8000 != 0;
    let z = r == 0;
    let c = a & 0x0001 != 0;
    (r, FlagEffects::Nzc { n, z, c })
}

// -----------------------------------------------------------------------------
// Test instructions
// -----------------------------------------------------------------------------

#[inline]
pub fn bit8(a: u8, b: u8) -> (u8, FlagEffects) {
    let r = a & b;
    let n = b & 0x80 != 0;
    let z = b & 0x40 != 0;
    let c = r == 0;
    (r, FlagEffects::Nzc { n, z, c })
}

#[inline]
pub fn bit16(a: u16, b: u16) -> (u16, FlagEffects) {
    let r = a & b;
    let n = b & 0x8000 != 0;
    let z = b & 0x4000 != 0;
    let c = r == 0;
    (r, FlagEffects::Nzc { n, z, c })
}

#[inline]
/// CMP, CPY, CPX - 8-bit
pub fn cmp8(a: u8, b: u8, c: bool) -> (u8, FlagEffects) {
    let (r, carry) = sbc8(a, b, c);
    let n = r & 0x80 != 0;
    let z = a == b;
    match carry {
        FlagEffects::Nvcz { c, .. } => (r, FlagEffects::Nzc { n, z, c }),
        _ => unreachable!("cmp8: Expected sbc8 to return FlagEffects::Nvcz")
    }
}

#[inline]
/// CMP, CPY, CPX - 16-bit
pub fn cmp16(a: u16, b: u16, c: bool) -> (u16, FlagEffects) {
    let (r, carry) = sbc16(a, b, c);
    let n = r & 0x8000 != 0;
    let z = a == b;
    match carry {
        FlagEffects::Nvcz { c, .. } => (r, FlagEffects::Nzc { n, z, c }),
        _ => unreachable!("cmp16: Expected sbc16 to return FlagEffects::Nvcz")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adc8_carry() {
        let (r, flags) = adc8(0xFF, 0x01, false);
        assert_eq!(r, 0x00);
        match flags {
            FlagEffects::Nvcz {n, v, c, z} => {
                assert!(c);
                assert!(!v);
            },
            _ => unreachable!("Expected adc8 flags variant to be FlagEffects::Nvcz")
        }

    }

    #[test]
    fn adc8_overflow() {
        // 0x7F + 0x01 = 0x80: positive + positive = negative → overflow
        let (r, flags) = adc8(0x7F, 0x01, false);
        assert_eq!(r, 0x80);
        match flags {
            FlagEffects::Nvcz {n, v, c, z} => {
                assert!(!c);
                assert!(v);
            }
            _ => unreachable!("Expected adc8 flags variant to be FlagEffects::Nvcz")
        }
    }

    #[test]
    fn sbc8_borrow() {
        // 0x00 - 0x01 with carry (no borrow) = 0xFF, carry clear
        let (r, flags) = sbc8(0x00, 0x01, true);
        assert_eq!(r, 0xFF);
        match flags {
            FlagEffects::Nvcz {n, v, c, z} => {
                assert!(!c);
            }
            _ => unreachable!("Expected sbc8 flags variant to be FlagEffects::Nvcz")
        }
    }
}
