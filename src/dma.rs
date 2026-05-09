//! DMA and HDMA channel registers.

#[derive(Clone, Debug, Default)]
pub struct DmaChannel {
    pub dmap: u8,
    pub dst_reg: u8,
    pub src_addr: u16,
    pub src_bank: u8,
    pub length: u16,   // also HDMA indirect address
    pub indirect_bank: u8,
    pub hdma_addr: u16,
    pub line_counter: u8,
    pub unused: u8,
}


pub struct Dma {
    pub channels: [DmaChannel; 8],
    pub pending_gdma: u8, // bitmask of GDMA channels to run ($420B write)
    pub pending_hdma: u8, // bitmask of HDMA channels ($420C)
}

impl Dma {
    pub fn new() -> Self {
        Self {
            channels: Default::default(),
            pending_gdma: 0,
            pending_hdma: 0,
        }
    }

    pub fn read_reg(&self, offset: u16) -> u8 {
        let ch = ((offset >> 4) & 0x7) as usize;
        let reg = offset & 0xF;
        match reg {
            0x0 => self.channels[ch].dmap,
            0x1 => self.channels[ch].dst_reg,
            0x2 => (self.channels[ch].src_addr & 0xFF) as u8,
            0x3 => (self.channels[ch].src_addr >> 8) as u8,
            0x4 => self.channels[ch].src_bank,
            0x5 => (self.channels[ch].length & 0xFF) as u8,
            0x6 => (self.channels[ch].length >> 8) as u8,
            0x7 => self.channels[ch].indirect_bank,
            0x8 => (self.channels[ch].hdma_addr & 0xFF) as u8,
            0x9 => (self.channels[ch].hdma_addr >> 8) as u8,
            0xA => self.channels[ch].line_counter,
            0xB | 0xF => self.channels[ch].unused,
            _ => 0xFF,
        }
    }

    pub fn write_reg(&mut self, offset: u16, val: u8) {
        let ch = ((offset >> 4) & 0x7) as usize;
        let reg = offset & 0xF;
        match reg {
            0x0 => self.channels[ch].dmap = val,
            0x1 => self.channels[ch].dst_reg = val,
            0x2 => {
                self.channels[ch].src_addr =
                    (self.channels[ch].src_addr & 0xFF00) | val as u16;
            }
            0x3 => {
                self.channels[ch].src_addr =
                    (self.channels[ch].src_addr & 0x00FF) | (val as u16) << 8;
            }
            0x4 => self.channels[ch].src_bank = val,
            0x5 => {
                self.channels[ch].length =
                    (self.channels[ch].length & 0xFF00) | val as u16;
            }
            0x6 => {
                self.channels[ch].length =
                    (self.channels[ch].length & 0x00FF) | (val as u16) << 8;
            }
            0x7 => self.channels[ch].indirect_bank = val,
            0x8 => {
                self.channels[ch].hdma_addr =
                    (self.channels[ch].hdma_addr & 0xFF00) | val as u16;
            }
            0x9 => {
                self.channels[ch].hdma_addr =
                    (self.channels[ch].hdma_addr & 0x00FF) | (val as u16) << 8;
            }
            0xA => self.channels[ch].line_counter = val,
            0xB | 0xF => self.channels[ch].unused = val,
            _ => {}
        }
    }
}

/// Returns the PPU register sequence for a given DMA transfer mode (bits 2:0 of DMAP).
pub fn transfer_mode_sequence(mode: u8) -> &'static [u8] {
    match mode & 0x07 {
        0 => &[0],            // 1 register, 1 byte
        1 => &[0, 1],         // 2 registers, 2 bytes (alternating)
        2 => &[0, 0],         // 1 register, 2 bytes
        3 => &[0, 0, 1, 1],   // 2 registers, 4 bytes
        4 => &[0, 1, 2, 3],   // 4 registers, 4 bytes
        5 => &[0, 1],         // same as mode 1 (mirror)
        6 => &[0, 0],         // same as mode 2 (mirror)
        7 => &[0, 0, 1, 1],   // same as mode 3 (mirror)
        _ => unreachable!()
    }
}
