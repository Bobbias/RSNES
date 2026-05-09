//! APU: SPC700 + DSP emulation.
//!
//! The APU communicates with the main CPU through four 8-bit ports ($2140–$2143).
//! Ports are stored in `ApuPorts` (a separate struct) so the bus can borrow them
//! independently of the Apu struct when dispatching MMIO.

use std::default;
use crate::constants::{MASTER_CLOCK_NTSC, SPC_CLOCK_NUM, SPC_IPL};

// -----------------------------------------------------------------------------
// Port communication (shared between Apu and Snes)
// -----------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct ApuPorts {
    /// Values the CPU writes to the SPC700 (CPU → APU direction).
    pub cpu_to_spc: [u8; 4],
    /// Values the SPC700 writes back (APU → CPU direction).
    pub spc_to_cpu: [u8; 4],
    /// Master cycle of the most recent CPU write to each port.
    pub cpu_write_cycle: [u64; 4],
    /// Master cycle of the most recent SPC700 write to each port.
    pub spc_write_cycle: [u64; 4],
}

// -----------------------------------------------------------------------------
// SPC700 registers
// -----------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Spc700Regs {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,   // stack pointer (page 1: $01xx)
    pub pc: u16,
    pub psw: PswFlags,   // processor status word
}

impl Default for Spc700Regs {
    fn default() -> Self {
        Self {
            a: 0,
            x: 0,
            y: 0,
            sp: 0xEF,
            pc: 0,
            psw: PswFlags::default(),
        }
    }
}

impl Spc700Regs {
    pub fn ya(&self) -> u16 { (self.y as u16) << 8 | self.a as u16 }
    pub fn set_ya(&mut self, v: u16) {
        self.y = (v >> 8) as u8;
        self.a = (v & 0xFF) as u8;
    }
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct PswFlags: u8 {
        const C = 0x01; // Carry
        const Z = 0x02; // Zero
        const I = 0x04; // IRQ enable (note: inverted vs 65816)
        const H = 0x08; // Half-carry
        const B = 0x10; // Break
        const P = 0x20; // Direct page (0=$00xx, 1=$01xx)
        const V = 0x40; // Overflow
        const N = 0x80; // Negative
    }
}

impl Default for PswFlags {
    fn default() -> Self {
        PswFlags::Z
    }
}

// -----------------------------------------------------------------------------
// DSP registers and state
// -----------------------------------------------------------------------------

/// One DSP voice channel.
#[derive(Clone, Debug, Default)]
pub struct DspVoice {
    pub vol_left: i8,   // $x0
    pub vol_right: i8,   // $x1
    pub pitch: u16,  // $x2 (lo) + $x3 (hi) — 14-bit
    pub srcn: u8,   // $x4: sample source number
    pub adsr1: u8,   // $x5
    pub adsr2: u8,   // $x6
    pub gain: u8,   // $x7
    pub envx: u8,   // $x8 (read-only)
    pub outx: u8,   // $x9 (read-only)
    // Internal envelope and BRR state — expand as needed
    pub envelope: i32,
    pub output: i16,
}

#[derive(Clone, Debug)]
pub struct Dsp {
    pub voices: [DspVoice; 8],
    pub vol_left: i8,   // $0C: main volume left
    pub vol_right: i8,   // $1C: main volume right
    pub evol_left: i8,   // $2C: echo volume left
    pub evol_right: i8,  // $3C: echo volume right
    pub kon: u8,   // $4C: key on
    pub kof: u8,   // $5C: key off
    pub flg: u8,   // $6C: flags (reset, mute, echo disable, noise clock)
    pub endx: u8,   // $7C: source end (read-only)
    pub efb: i8,   // $0D: echo feedback
    pub pmon: u8,   // $2D: pitch modulation enable
    pub non: u8,   // $3D: noise enable
    pub eon: u8,   // $4D: echo enable
    pub dir: u8,   // $5D: sample directory address ($dir << 8)
    pub esa: u8,   // $6D: echo start address
    pub edl: u8,   // $7D: echo delay (ring buffer length)
    pub fir: [i8; 8], // $xF: FIR filter coefficients
    pub regs: [u8; 0x80], // raw register shadow (for reads)

    // Audio output ring buffer (32040 Hz stereo, i16)
    pub sample_counter: u32,
    pub output_buf: Vec<(i16, i16)>,
}

impl Default for Dsp {
    fn default() -> Self {
        Self {
            voices: Default::default(),
            vol_left: 0,
            vol_right: 0,
            evol_left: 0,
            evol_right: 0,
            kon: 0,
            kof: 0,
            flg: 0xE0, // reset + mute + echo disable
            endx: 0,
            efb: 0,
            pmon: 0,
            non: 0,
            eon: 0,
            dir: 0,
            esa: 0,
            edl: 0,
            fir: [0; 8],
            regs: [0; 0x80],
            sample_counter: 0,
            output_buf: Vec::with_capacity(800), // ~1 frame at 32040 Hz / 60
        }
    }
}

// -----------------------------------------------------------------------------
// APU top-level struct
// -----------------------------------------------------------------------------

pub struct Apu {
    pub regs: Spc700Regs,
    pub psw: PswFlags,
    pub ram: Box<[u8; 0x10000]>, // 64 KB SPC700 RAM
    pub dsp: Dsp,
    pub cycles: u64, // master cycles the APU has been advanced to
    pub spc_frac: u64, // fractional cycle accumulator
}

impl Apu {
    pub fn new() -> Self {
        let mut apu = unsafe {
            Self {
                regs: Spc700Regs::default(),
                psw: PswFlags::default(),
                ram: Box::new_zeroed().assume_init(),
                dsp: Dsp::default(),
                cycles: 0,
                spc_frac: 0,
            }
        };
        apu.boot_rom_init();
        apu
    }

    /// Initialise IPL ROM area and reset vector.
    fn boot_rom_init(&mut self) {
        // The SPC700 IPL ROM occupies $FFC0–$FFFF (64 bytes).
        // Real emulators include the actual IPL ROM bytes.
        // Stubbed here — replace with real IPL ROM data.
        self.ram[0xFFFC ..= 0xFFFF].copy_from_slice(SPC_IPL.as_slice())
    }

    // -------------------------------------------------------------------------
    // Catch-up execution
    // -------------------------------------------------------------------------

    /// Run the SPC700 until it has reached `target` master cycles.
    pub fn run_until(&mut self, target: u64, ports: &mut ApuPorts) {
        while self.cycles < target {
            let spc_cycles = self.spc700_step(ports);
            // Convert SPC700 cycles to master cycles (ratio 1024000/21477272)
            // Use fixed-point to avoid floating point: accumulate numerator
            self.spc_frac += spc_cycles as u64 * MASTER_CLOCK_NTSC;
            self.cycles += self.spc_frac / SPC_CLOCK_NUM;
            self.spc_frac %= SPC_CLOCK_NUM;
        }
    }

    /// Called by the scheduler for fixed-ratio stepping.
    /// Returns master cycles consumed.
    pub fn step(&mut self, ports: &mut ApuPorts) -> u64 {
        let spc_cycles = self.spc700_step(ports);
        self.dsp_step(spc_cycles);

        // Convert SPC cycles to master cycles
        self.spc_frac += spc_cycles * MASTER_CLOCK_NTSC;
        let master = self.spc_frac / SPC_CLOCK_NUM;
        self.spc_frac %= SPC_CLOCK_NUM;
        self.cycles += master;
        master
    }

    // -------------------------------------------------------------------------
    // SPC700 step (stub)
    // -------------------------------------------------------------------------

    fn spc700_step(&mut self, ports: &mut ApuPorts) -> u64 {
        // TODO: fetch opcode from self.ram[self.regs.pc], decode, execute.
        // Return the number of SPC700 clock cycles consumed.
        //
        // Port reads: self.ram[0x00F4..=0x00F7] should reflect ports.cpu_to_spc
        // Port writes: writing self.ram[0x00F4..=0x00F7] updates ports.spc_to_cpu
        //
        // For now: advance by 2 cycles (NOP-equivalent) to keep the scheduler happy.
        self.regs.pc = self.regs.pc.wrapping_add(1);
        2
    }

    // -------------------------------------------------------------------------
    // DSP step
    // -------------------------------------------------------------------------

    fn dsp_step(&mut self, spc_cycles: u64) {
        // The DSP outputs one stereo sample every 32 SPC700 clocks.
        self.dsp.sample_counter += spc_cycles as u32;
        while self.dsp.sample_counter >= 32 {
            self.dsp.sample_counter -= 32;
            let (l, r) = self.mix_voices();
            self.dsp.output_buf.push((l, r));
        }
    }

    /// Mix all 8 DSP voices to a stereo sample.
    fn mix_voices(&self) -> (i16, i16) {
        let mut left = 0i32;
        let mut right = 0i32;

        for voice in &self.dsp.voices {
            left += voice.output as i32 * voice.vol_left as i32;
            right += voice.output as i32 * voice.vol_right as i32;
        }

        // Apply main volume (7-bit signed, stored as i8)
        left = left * self.dsp.vol_left as i32 / 128;
        right = right * self.dsp.vol_right as i32 / 128;

        // Clamp to i16
        let clamp = |v: i32| v.max(i16::MIN as i32).min(i16::MAX as i32) as i16;
        (clamp(left >> 7), clamp(right >> 7))
    }

    // -------------------------------------------------------------------------
    // DSP register access (called by SPC700 when it reads/writes $00F2/$00F3)
    // -------------------------------------------------------------------------

    pub fn dsp_read(&self, addr: u8) -> u8 {
        self.dsp.regs[addr as usize & 0x7F]
    }

    pub fn dsp_write(&mut self, addr: u8, val: u8) {
        let a = addr as usize & 0x7F;
        self.dsp.regs[a] = val;
        let voice = a >> 4;
        match a & 0x0F {
            0x0 => self.dsp.voices[voice].vol_left = val as i8,
            0x1 => self.dsp.voices[voice].vol_right = val as i8,
            0x2 => self.dsp.voices[voice].pitch = (self.dsp.voices[voice].pitch & 0xFF00) | val as u16,
            0x3 => self.dsp.voices[voice].pitch = (self.dsp.voices[voice].pitch & 0x00FF) | ((val as u16 & 0x3F) << 8),
            0x4 => self.dsp.voices[voice].srcn = val,
            0x5 => self.dsp.voices[voice].adsr1 = val,
            0x6 => self.dsp.voices[voice].adsr2 = val,
            0x7 => self.dsp.voices[voice].gain = val,
            0xF => {
                // FIR coefficient for voice index
                if voice < 8 { self.dsp.fir[voice] = val as i8; }
            }
            _ => match a {
                0x0C => self.dsp.vol_left = val as i8,
                0x1C => self.dsp.vol_right = val as i8,
                0x2C => self.dsp.evol_left = val as i8,
                0x3C => self.dsp.evol_right = val as i8,
                0x4C => self.dsp.kon = val,
                0x5C => self.dsp.kof = val,
                0x6C => self.dsp.flg = val,
                0x0D => self.dsp.efb = val as i8,
                0x2D => self.dsp.pmon = val,
                0x3D => self.dsp.non = val,
                0x4D => self.dsp.eon = val,
                0x5D => self.dsp.dir = val,
                0x6D => self.dsp.esa = val,
                0x7D => self.dsp.edl = val,
                _ => {}
            }
        }
    }

    /// Drain the DSP output buffer, returning samples since last call.
    pub fn drain_samples(&mut self) -> Vec<(i16, i16)> {
        std::mem::take(&mut self.dsp.output_buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spc700_ipl_initialization_is_correct() {
        let apu = Apu::new();
        let ram_ipl = &apu.ram[0xFFFC..=0xFFFF];
        let const_ipl = SPC_IPL.as_slice();
        assert_eq!(ram_ipl, const_ipl);
        assert_eq!(ram_ipl.len(), 64);
        assert_eq!(apu.regs.sp, 0xEF);
    }

    fn spc700_flags_initialization_is_correct() {
        let apu = Apu::new();
        assert_eq!(apu.psw, PswFlags::Z);
        assert_eq!(apu.psw.bits(), 0x02u8)
    }
}
