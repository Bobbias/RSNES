use i24::{i24, I24Bytes, I24};
use bitfield_struct::bitfield;
use crate::framebuffer::SharedFramebuffer;

pub struct Ppu {
    pub vram: Box<[u8; 0x10000]>,
    pub oam: Box<[u8; 0x220]>,
    pub cgram: Box<[u8; 0x200]>,
    pub regs: PpuRegs,
    pub dot: u16,
    pub scanline: u16,
    pub cycles: u64,
    pub framebuffer: SharedFramebuffer,
}

/// A write-twice register. First write = low byte, second write = high byte.
/// The latch resets on frame start or explicit reset.
#[derive(Default, Clone, Copy, Debug)]
pub struct WriteTwice {
    value: u16,
    latch: u8,
    flip: bool,
}

impl WriteTwice {
    pub fn write(&mut self, val: u8) -> u16 {
        if !self.flip {
            self.latch = val;
            self.flip = true;
        } else {
            self.value = (val as u16) << 8 | self.latch as u16;
            self.flip = false;
        }
        self.value
    }

    pub fn value(&self) -> u16 { self.value }

    pub fn reset_latch(&mut self) {
        self.flip = false;
        self.latch = 0;
    }
}

/// A read-twice register. Captures a value; reads return lo then hi.
#[derive(Default, Clone, Copy, Debug)]
pub struct ReadTwice {
    captured: u16,
    flip: bool,
}

impl ReadTwice {
    pub fn capture(&mut self, val: u16) {
        self.captured = val;
        self.flip = false;
    }

    pub fn read(&mut self) -> u8 {
        let byte = if !self.flip {
            (self.captured & 0xFF) as u8
        } else {
            (self.captured >> 8) as u8
        };
        self.flip = !self.flip;
        byte
    }

    pub fn reset_latch(&mut self) {
        self.flip = false;
    }
}

/// A register with a write latch that doesn't affect the main value
/// until both bytes arrive (used for Mode 7 matrix registers).
#[derive(Default, Clone, Copy, Debug)]
pub struct SignedWriteTwice {
    value: i16,
    latch: u8,
    flip: bool,
    bits: u8,  // significant bits for sign extension (e.g. 13 for M7 scroll)
}

impl SignedWriteTwice {
    pub fn new(significant_bits: u8) -> Self {
        Self { bits: significant_bits, ..Default::default() }
    }

    pub fn write(&mut self, val: u8) {
        if !self.flip {
            self.latch = val;
            self.flip = true;
        } else {
            let raw = (val as u16) << 8 | self.latch as u16;
            let shift = 16 - self.bits;
            // sign extend by shifting left then arithmetic right
            self.value = ((raw << shift) as i16) >> shift;
            self.flip = false;
        }
    }

    pub fn value(&self) -> i16 { self.value }
}

#[derive(Debug, Clone)]
pub enum PpuRegWrite {
    // raw byte; PPU tracks latch internally
    IniDisp(u8),
    ObjSel(u8),
    OamAddl(u8),
    OamAddh(u8),
    OamData(u8),
    BgMode(u8),
    Mosaic(u8),
    Bg1Sc(u8),
    Bg2Sc(u8),
    Bg3Sc(u8),
    Bg4Sc(u8),
    Bg12Nba(u8),
    Bg34Nba(u8),
    Bg1HofsOrM7Hofs(u8),
    Bg1VofsOrM7Hofs(u8),
    Bg2Hofs(u8),
    Bg2Vofs(u8),
    Bg3Hofs(u8),
    Bg3Vofs(u8),
    Bg4Hofs(u8),
    Bg4Vofs(u8),
    Vmain(u8),
    VramAddrLo(u8),
    VramAddrHi(u8),
    VramDataLo(u8),
    VramDataHi(u8),
    M7Sel(u8),
    M7A(u8),
    M7B(u8),
    M7C(u8),
    M7D(u8),
    M7X(u8),
    M7Y(u8),
    CgramAddr(u8),
    CgramData(u8),
    W12Sel(u8),
    W34Sel(u8),
    Wh0(u8),
    Wh1(u8),
    Wh2(u8),
    Wh3(u8),
    WBgLog(u8),
    WObjLog(u8),
    TM(u8),
    TS(u8),
    TMW(u8),
    TSW(u8),
    CgwSel(u8),
    CgAdSub(u8),
    ColData(u8),
    SetIni(u8),
}

#[derive(PartialEq, Debug)]
#[repr(u8)]
pub enum VramIncrMode {
    AfterLowByte,   // VMAIN bit 7 = 0: increment after writing $2118
    AfterHighByte,  // VMAIN bit 7 = 1: increment after writing $2119
}

impl VramIncrMode {
    pub const fn from_bits(bits: u8) -> Self {
        match bits {
            0 => VramIncrMode::AfterLowByte,
            1 => VramIncrMode::AfterHighByte,
            _ => unreachable!(),
        }
    }

    pub const fn into_bits(self) -> u8 {
        match self {
            VramIncrMode::AfterLowByte => 0,
            VramIncrMode::AfterHighByte => 1,
        }
    }
}

#[derive(Debug)]
pub struct MpyReg(I24Bytes);

impl Default for MpyReg {
    fn default() -> Self {
        Self {
            0: I24Bytes::try_from([0; 3]).expect("Couldn't construct I24Bytes from [0; 3]"),
        }
    }
}

impl MpyReg {
    pub fn read_mpyl(&self) -> u8 {
        self.0.to_bytes()[0]
    }
    pub fn read_mpym(&self) -> u8 {
        self.0.to_bytes()[1]
    }
    pub fn read_mpyh(&self) -> u8 {
        self.0.to_bytes()[2]
    }
}

#[derive(Default, Debug)]
pub struct PpuRegs {
    pub inidisp: u8,              // $2100 - F... BBBB - Forced blanking (F), screen brightness (B).
    pub objsel: u8,               // $2101 - SSSN NbBB - OBJ sprite size (S), name secondary select (N), name base
                                  //                     address (B).
    pub oam_addr: u16,            // $2102 - AAAA AAAA - OAM word address (A).
                                  // $2103 - P... ...B - Priority rotation (P), address high bit (B).
    pub oam_data: WriteTwice,     // $2104 - DDDD DDDD - OAM data write byte (2x for word) (D), increments OAMADD byte.
    pub bgmode: u8,               // $2105 - 4321 PMMM - Tilemap tile size (#), BG3 priority (P), BG mode (M).
    pub mosaic: u8,               // $2106 - SSSS 4321 - Mosaic size (S), mosaic BG enable (#).
    pub bgsc: [u8; 4],            // $2107, $2108, $2109, $210A - AAAA AAYX - Tilemap VRAM address (A), vertical
                                  //                                          tilemap count (Y), horizontal tilemap count (X)
    // BG scroll — each is write-twice
    pub bg_hofs: [WriteTwice; 4], // $210D, $210F, $2111, $2113 - .... ..XX XXXX XXXX - BG horizontal scroll (X).
                                  // $210D - ...x xxxx xxxx xxxx - Mode 7 horizontal scroll (x).
    pub bg_vofs: [WriteTwice; 4], // $210E, $2110, $2112, $2114 - .... ..YY YYYY YYYY - BG vertical scroll (Y).
                                  // $210E - ...y yyyy yyyy yyyy - Mode 7 vertical scroll (y).
    pub vmain: Vmain,             // $2115 - M... RRII - VRAM address increment mode (M), remapping (R), increment
    // size (I).
    pub vram_addr: u16,           // $2116 - LLLL LLLL - VRAM word address.
                                  // $2117 - HHHH HHHH
    pub vram_data: u16,           // $2118 - LLLL LLLL - VRAM data write. Increments VMADD after write according to VMAIN setting.
                                  // $2119 - HHHH HHHH
    pub m7sel: u8,                // $211A - RF.. ..YX - Mode 7 tilemap repeat (R), fill (F), flip vertical (Y), flip horizontal (X).

    // Mode 7 matrix — 13-bit signed write-twice
    pub m7a: SignedWriteTwice,    // $211B - DDDD DDDD dddd dddd - Mode 7 matrix A or signed 16-bit multiplication factor.
    pub m7b: SignedWriteTwice,    // $211C - DDDD DDDD dddd dddd - Mode 7 matrix B or signed 8-bit multiplication factor.
    pub m7c: SignedWriteTwice,    // $211D - DDDD DDDD dddd dddd - Mode 7 matrix C
    pub m7d: SignedWriteTwice,    // $211E - DDDD DDDD dddd dddd - Mode 7 matrix D
    pub m7x: SignedWriteTwice,    // $211F - ...X XXXX XXXX XXXX - Mode 7 center X
    pub m7y: SignedWriteTwice,    // $2120 - ...Y YYYY YYYY YYYY - Mode 7 center Y

    pub cgram_addr: u8,           // $2121 - AAAA AAAA - CGRAM word address.
    pub cgram_data: u16,          // $2122 - .BBB BBGG GGGR RRRR - CGRAM data write, increments CGADD byte address after each write.
                                  // NOTE: cgram_data is not WriteTwice because it has additional latch logic
    pub w12sel: u8,               // $2123 - DdCc BbAa - Enable (ABCD) and Invert (abcd) windows for BG1 (AB) and BG2 (CD).
    pub w34sel: u8,               // $2124 - HhGg FfEe - Enable (EFGH) and Invert (efgh) windows for BG3 (EF) and BG4 (GH).
    pub wobjsel: u8,              // $2125 - LlKk JjIi - Enable (IJKL) and Invert (ijkl) windows for OBJ (IJ) and color (KL).
    pub wh0: u8,                  // $2126 - LLLL LLLL - Window 1 left position.
    pub wh1: u8,                  // $2127 - RRRR RRRR - Window 1 right position.
    pub wh2: u8,                  // $2128 - LLLL LLLL - Window 2 left position.
    pub wh3: u8,                  // $2129 - RRRR RRRR - Window 2 right position.
    pub wbglog: u8,               // $212A - 4433 2211 - Window mask logic for BG layers (00=OR, 01=AND, 10=XOR, 11=XNOR).
    pub wobjlog: u8,              // $212B - .... CCOO - Window mask logic for OBJ (O) and color (C).
    pub tm: u8,                   // $212C - ...O 4321 - Main screen layer enable (PPU registers#).
    pub ts: u8,                   // $212D - ...O 4321 - Sub screen layer enable (#).
    pub tmw: u8,                  // $212E - ...O 4321 - Main screen layer window enable.
    pub tsw: u8,                  // $212F - ...O 4321 - Sub screen layer window enable.
    pub cgwsel: u8,               // $2130 - MMSS ..AD - main/sub screen color window black/transparent regions (MS), fixed/subscreen (A), direct color (D).
    pub cgadsub: u8,              // $2131 - MHBO 4321 - Color math add/subtract (M), half (H), backdrop (B), layer enable (O4321).
    pub coldata: u8,              // $2132 - BGRC CCCC - Fixed color channel select (BGR) and value (C).
    pub setini: u8,               // $2133 - EX.. HOiI - External sync (E), EXTBG (X), Hi-res (H), Overscan (O), OBJ interlace (i), Screen interlace (I).
    pub mpy: MpyReg,              // $2134 - LLLL LLLL - 24-bit signed multiplication result.
                                  // $2135 - MMMM MMMM
                                  // $2136 - HHHH HHHH
    pub h_latch: u8,              // $2137 - Software latch for H/V counters. Reading this triggers $213C and $213D
    pub v_latch: u8,              //         to contain the instantaneous horizontal/vertical scan position. The value
                                  //         read is open bus.
                                  // $2138 - DDDD DDDD - Read OAM data byte, increments OAMADD byte.
    // VRAM read prefetch buffer
    pub vmdatalread: u8,          // $2139 - LLLL LLLL - VRAM data read. Increments VMADD after read according to VMAIN setting.
    pub vmdatahread: u8,          // $213A - HHHH HHHH

    pub cgdataread: ReadTwice,    // $213B - .BBB BBGG GGGR RRRR - CGRAM data read, increments CGADD byte address after each write.
    pub ophct: ReadTwice,         // $213C - ...H HHHH HHHH HHHH - Output horizontal counter.
    pub opvct: ReadTwice,         // $213D - ...V VVVV VVVV VVVV - Output vertical counter.
    pub stat77: u8,               // $213E - TRM. VVVV - Sprite overflow (T), sprite tile overflow (R), master/slave (M), PPU1 version (V).
    pub stat78: u8,               // $213F - FL.M VVVV - Interlace field (F), counter latch value (L), NTSC/PAL (M), PPU2 version (V).

    // Write latches for OAM and CGRAM
    pub oam_write_latch: u8,
    pub oam_latch_valid: bool, // whether latch holds meaningful data
    pub cgram_write_latch: u8,
    pub cgram_flip: bool,  // false = next write is low byte

    // PPU chip open-bus MDR
    pub ppu1_mdr: u8,
    pub ppu2_mdr: u8,


    pub vram_read_lo: u8,
    pub vram_read_hi: u8,
}

impl PpuRegs {
    pub(crate) fn vmain_incr_mode(&self) -> VramIncrMode {
        self.vmain.increment_mode()
    }
}

#[bitfield(u8)]
struct Vmain {
    #[bits(2, from = VmainIncrementAmount::from_bits, into = VmainIncrementAmount::into_bits)]
    incr_size: VmainIncrementAmount,
    #[bits(2, from = VramAddrRemapMode::from_bits, into = VramAddrRemapMode::into_bits)]
    remapping_mode: VramAddrRemapMode,
    #[bits(3)]
    __: u8,
    #[bits(1, from = VramIncrMode::from_bits, into = VramIncrMode::into_bits)]
    increment_mode: VramIncrMode,
}

impl Vmain {
    pub fn increment_size(&self) -> u16 {
        match self.incr_size() {
            VmainIncrementAmount::Inc1 => 1,
            VmainIncrementAmount::Inc32 => 32,   // increment by 32 words (one tile row in a 32-tile-wide map)
            VmainIncrementAmount::Inc128 { .. } => 128,  // increment by 128 words
        }
    }
}

struct VramAddr(u16);

#[derive(Debug)]
#[repr(u8)]
enum VramAddrRemapMode {
    None,
    Rot8,
    Rot9,
    Rot10
}

impl VramAddrRemapMode {
    pub const fn from_bits(bits: u8) -> Self {
        match bits {
            0 => VramAddrRemapMode::None,
            1 => VramAddrRemapMode::Rot8,
            2 => VramAddrRemapMode::Rot9,
            3 => VramAddrRemapMode::Rot10,
            _ => unreachable!()
        }
    }

    pub const fn into_bits(self) -> u8 {
        match self {
            VramAddrRemapMode::None => 0,
            VramAddrRemapMode::Rot8 => 1,
            VramAddrRemapMode::Rot9 => 2,
            VramAddrRemapMode::Rot10 => 3
        }
    }
}

impl VramAddr {
    fn remap_addr(&self, mode: VramAddrRemapMode) -> VramAddr {
        match mode {
            VramAddrRemapMode::None => VramAddr(self.0),
            VramAddrRemapMode::Rot8 => {
                // 8-bit rotate: bits 10:0 rotate left by 3
                let fixed = self.0 & 0xF800;
                let rotating = self.0 & 0x07FF;
                let rotated = ((rotating << 3) | (rotating >> 8)) & 0x07FF;
                Self { 0: fixed | rotated }
            }
            VramAddrRemapMode::Rot9 => {
                // 9-bit rotate: bits 11:0 rotate left by 3
                let fixed = self.0 & 0xF000;
                let rotating = self.0 & 0x0FFF;
                let rotated = ((rotating << 3) | (rotating >> 9)) & 0x0FFF;
                Self { 0: fixed | rotated }
            }
            VramAddrRemapMode::Rot10 => {
                // 10-bit rotate: bits 12:0 rotate left by 3
                let fixed = self.0 & 0xE000;
                let rotating = self.0 & 0x1FFF;
                let rotated = ((rotating << 3) | (rotating >> 10)) & 0x1FFF;
                Self { 0: fixed | rotated }
            }
        }
    }
}


#[derive(Debug)]
#[repr(u8)]
enum VmainIncrementAmount {
    Inc1,
    Inc32,
    Inc128 {val: VmainInc128Bits}
}

impl VmainIncrementAmount {
    pub const fn from_bits(bits: u8) -> Self {
        debug_assert!(bits <= 3, "Cannot construct VmainIncrementAmount from invalid value (bits is greater than 3)");
        // SAFETY: caller guarantees values are within range
        match bits & 0b11 {
            0b00 => VmainIncrementAmount::Inc1,
            0b01 => VmainIncrementAmount::Inc32,
            b @ (0b10 | 0b11) => VmainIncrementAmount::Inc128{ val: VmainInc128Bits::new(b)},
            _ => unreachable!(),
        }
    }

    pub const fn into_bits(self) -> u8 {
        match self {
            VmainIncrementAmount::Inc1 => 0b00,
            VmainIncrementAmount::Inc32 => 0b01,
            VmainIncrementAmount::Inc128 { val } => val.get(),
        }
    }
}

#[rustc_layout_scalar_valid_range_start(2)]
#[rustc_layout_scalar_valid_range_end(3)]
#[repr(transparent)]
#[derive(Debug)]
struct VmainInc128Bits(u8);
impl VmainInc128Bits {
    #[inline]
    pub const fn new(bits: u8) -> Self {
        debug_assert!(bits == 2 || bits == 3);
        // SAFETY: caller guarantees 2 or 3
        unsafe {
            Self(bits)
        }
    }

    #[inline]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl Clone for VmainInc128Bits {
    #[inline]
    fn clone(&self) -> Self {
        debug_assert!(self.0 == 2 || self.0 == 3);

        unsafe {
            Self(self.0)
        }
    }
}

// impl PpuRegs {
//     pub fn vmain_increment_amount(vmain: Vmain) -> u16 {
//
//     }
// }

// impl PpuRegs {
//     pub(crate) fn vram_translated_addr(&self, addr: u16) -> u16 {
//         match (self.vmain >> 2) & 0x03 {
//             0 => addr,   // no translation
//
//             1 => {
//                 // 8-bit rotate: bits 10:0 rotate left by 3
//                 let fixed = addr & 0xF800;
//                 let rotating = addr & 0x07FF;
//                 let rotated = ((rotating << 3) | (rotating >> 8)) & 0x07FF;
//                 fixed | rotated
//             }
//
//             2 => {
//                 // 9-bit rotate: bits 11:0 rotate left by 3
//                 let fixed = addr & 0xF000;
//                 let rotating = addr & 0x0FFF;
//                 let rotated = ((rotating << 3) | (rotating >> 9)) & 0x0FFF;
//                 fixed | rotated
//             }
//
//             3 => {
//                 // 10-bit rotate: bits 12:0 rotate left by 3
//                 let fixed = addr & 0xE000;
//                 let rotating = addr & 0x1FFF;
//                 let rotated = ((rotating << 3) | (rotating >> 10)) & 0x1FFF;
//                 fixed | rotated
//             }
//
//             _ => unreachable!()
//         }
//     }
// }
// 0x200
impl Ppu {
    pub fn new() -> Self {
        Self {
            vram: match vec![0; 0x10000].into_boxed_slice().try_into() {
                Ok(arr) => arr,
                Err(_) => panic!("Size mismatch")
            },
            oam: match vec![0; 0x220].into_boxed_slice().try_into() {
                Ok(arr) => arr,
                Err(_) => panic!("Size mismatch")
            },
            cgram: match vec![0; 0x200].into_boxed_slice().try_into() {
                Ok(arr) => arr,
                Err(_) => panic!("Size mismatch")
            },
            regs: Default::default(),
            dot: 0,
            scanline: 0,
            cycles: 0,
            framebuffer: match vec![0; 256 * 224].into_boxed_slice().try_into() {
                Ok(arr) => arr,
                Err(_) => panic!("Size mismatch")
            },
        }
    }

    // Takes only what it needs from bus — not the whole bus
    pub fn read(&mut self, offset: u16, mdr: u8) -> u8 {
        match offset {
            0x2134 => self.regs.mpy.read_mpyl(),
            0x2135 => self.regs.mpy.read_mpym(),
            0x2136 => self.regs.mpy.read_mpyh(),
            0x213C => {
                // Reading this register has a side effect (flip internal latch)
                // Return the value; side effect handled by caller
                self.regs.ophct.read()
            }
            _ => mdr,
        }
    }

    /// Called during dot-by-dot rendering as events arrive
    pub fn apply_reg_write(&mut self, write: PpuRegWrite) {
        match write {
            PpuRegWrite::VramDataLo(val) => {
                let addr = self.vram_translated_addr();
                self.vram[addr as usize * 2] = val;

                // Increment NOW if mode = AfterLowByte
                if self.regs.vmain.increment_mode() == VramIncrMode::AfterLowByte {
                    self.regs.vram_addr = self.regs.vram_addr
                        .wrapping_add(self.regs.vmain.increment_size());
                }
            }

            PpuRegWrite::Bg1HofsOrM7Hofs(val) => {
                self.regs.bg_hofs[0].write(val);
            }
            PpuRegWrite::VramAddrLo(val) => {
                self.regs.vram_addr = (self.regs.vram_addr & 0xFF00) | val as u16;
                self.do_vram_prefetch();
            }
            PpuRegWrite::CgramData(val) => {
                self.regs.cgram_write_latch = val;
                self.cgram[self.regs.cgram_addr as usize] = val;
            }
            // ...
            _ => todo!()
        }
    }

    fn write_cgram(&mut self, val: u8) {
        if !self.regs.cgram_flip {
            self.regs.cgram_write_latch = val;
        } else {
            let word = ((val as u16 & 0x7F) << 8) | self.regs.cgram_write_latch as u16;
            let cgaddr = self.regs.cgram_addr as usize;
            let next = self.regs.cgram_addr.wrapping_add(1);
            self.cgram[cgaddr..=next as usize].copy_from_slice(&word.to_le_bytes());
            self.regs.cgram_addr = next;
        }
        self.regs.cgram_flip = !self.regs.cgram_flip;
    }

    /// Called when $2116 or $2117 is written (VRAM address set)
    fn do_vram_prefetch(&mut self) {
        let addr = self.vram_translated_addr() as usize;
        // Fill both halves of the prefetch buffer immediately
        self.regs.vram_read_lo = self.vram[addr * 2];
        self.regs.vram_read_hi = self.vram[addr * 2 + 1];
    }

    /// $2139 read
    fn read_vram_lo(&mut self) -> u8 {
        // Return current prefetch, THEN refill and maybe increment
        let val = self.regs.vram_read_lo;
        self.regs.ppu1_mdr = val;

        // Refill prefetch at current address
        let addr = self.vram_translated_addr() as usize;
        self.regs.vram_read_lo = self.vram[addr * 2];
        self.regs.vram_read_hi = self.vram[addr * 2 + 1];

        // Increment if configured for low-byte access
        if self.regs.vmain_incr_mode() == VramIncrMode::AfterLowByte {
            self.regs.vram_addr = self.regs.vram_addr
                .wrapping_add(self.regs.vmain.increment_size());
        }

        val
    }

    /// $213A read
    fn read_vram_hi(&mut self) -> u8 {
        let val = self.regs.vram_read_hi;
        self.regs.ppu1_mdr = val;

        let addr = self.vram_translated_addr() as usize;
        self.regs.vram_read_lo = self.vram[addr * 2];
        self.regs.vram_read_hi = self.vram[addr * 2 + 1];

        if self.regs.vmain_incr_mode() == VramIncrMode::AfterHighByte {
            self.regs.vram_addr = self.regs.vram_addr
                .wrapping_add(self.regs.vmain.increment_size());
        }

        val
    }

    #[allow(unused_parens)] /// VRAM address translation (controlled by VMAIN bits 3:2)
    fn vram_translated_addr(&self) -> u16 {
        let addr = self.regs.vram_addr;
        match self.regs.vmain.0 & 0x0C {
            0x00 => addr,                          // no translation
            0x04 => {                              // 8-bit rotate
                let lo = (addr & 0x00FF) << 3;
                let hi = (addr & 0xF800);
                let md = (addr & 0x0700) >> 5;
                hi | lo | md
            }
            0x08 => {                              // 9-bit rotate
                let lo = (addr & 0x01FF) << 3;
                let hi = (addr & 0xF000);
                let md = (addr & 0x0E00) >> 6;
                hi | lo | md
            }
            0x0C => {                              // 10-bit rotate
                let lo = (addr & 0x03FF) << 3;
                let hi = (addr & 0xE000) >> 2;
                let md = (addr & 0x1C00) >> 7;
                hi | lo | md
            }
            _ => addr,
        }
    }
}
