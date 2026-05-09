use std::ptr::NonNull;
use crate::memory::{PageTable, SystemMemory, PageFlags, PAGE_SIZE};
use crate::cart::Cartridge;
use crate::event_queue::{EventQueue, PpuEvent};
use crate::apu::ApuPorts;
use crate::constants::{MMIO_PPU_READ_RANGE, MMIO_PPU_WRITE_RANGE};

pub trait Bus {
    fn read(&mut self, addr: u32) -> u8;
    fn write(&mut self, addr: u32, val: u8);
    fn cycles(&self) -> u64;
    fn add_cycles(&mut self, n: u64);
}

// Single-threaded bus holds mutable refs — only lives for one CPU step
pub struct CpuBus<'a> {
    pub wram: &'a mut [u8; 0x20000],
    pub cart: &'a Cartridge,
    pub ppu_queue: &'a mut EventQueue<PpuEvent>,
    pub apu_ports: &'a mut ApuPorts,
    pub cycles: u64,
}

impl<'a> CpuBus<'a> {
    pub(crate) fn new_no_sram() -> _ {
        Self {
            wram: Default::default(),
            cart:
        }
    }
}

impl Bus for CpuBus<'_> {
    fn read(&mut self, addr: u32) -> u8 {

        // page table dispatch here
        todo!()
    }
    fn write(&mut self, addr: u32, val: u8) {
        // PPU reg writes go to ppu_queue with cycle timestamp
        let offset = (addr & 0xFFFF) as u16;
        if MMIO_PPU_WRITE_RANGE.contains(&offset) {
            self.ppu_queue.push(PpuEvent::RegWrite {
                cycle: self.cycles,
                reg: (addr & 0x3F) as u8,
                val,
            });
            return;
        }
        if (0x140..=0x2143).contains(&offset) {
            todo!()
        }
        todo!()
    }

    fn cycles(&self) -> u64 {
        self.cycles
    }

    fn add_cycles(&mut self, n: u64) {
        self.cycles += n;
    }
}

// pub struct Bus {
//     pub pages: PageTable,
//     pub memory: SystemMemory,
//     pub mdr: u8,           // memory data register (open bus value)
//     // Reference to MMIO handler — we'll use a callback or a separate struct
//     pub cycles: u64,   // current master cycle (updated by scheduler)
//
//     // WRAM sequential-access port ($2180–$2183)
//     pub wram_addr: u32,  // 17-bit address into wram
// }
//
// impl Bus {
//     pub fn new(cartridge: Cartridge) -> Bus {
//         Self {
//             pages: PageTable::new(),
//             memory: SystemMemory::new(cartridge.sram_size),
//             mdr: 0,
//             cycles: 0,
//             wram_addr: 0,
//         }
//     }
//
//     pub fn new_no_sram() -> Bus {
//         Self {
//             pages: PageTable::new(),
//             memory: SystemMemory::new(0),
//             mdr: 0,
//             cycles: 0,
//             wram_addr: 0,
//         }
//     }
//
//     #[inline]
//     pub fn read(&mut self, addr: u32) -> u8 {
//         let page_idx = (addr >> 8) as usize;
//
//         // SAFETY: pointers in the table point into memory owned by self.memory
//         // or into ROM owned by the Cartridge. Both outlive the Bus.
//         if let Some(ptr) = self.pages.read[page_idx] {
//             let val = unsafe { *ptr.as_ptr().add((addr & 0xFF) as usize) };
//             self.mdr = val;
//             return val;
//         }
//
//         let flags = self.pages.flags[page_idx];
//
//         if flags.contains(PageFlags::MMIO) {
//             let val = self.mmio_read(addr);
//             self.mdr = val;
//             return val;
//         }
//
//         // Unmapped / open bus
//         self.mdr
//     }
//
//     #[inline]
//     pub fn write(&mut self, addr: u32, val: u8) {
//         let page_idx = (addr >> 8) as usize;
//
//         if let Some(ptr) = self.pages.write[page_idx] {
//             // SAFETY: same as read
//             unsafe { *ptr.as_ptr().add((addr & 0xFF) as usize) = val; }
//             return;
//         }
//
//         let flags = self.pages.flags[page_idx];
//
//         if flags.contains(PageFlags::MMIO) {
//             self.mmio_write(addr, val);
//             return;
//         }
//
//         // ROM write or unmapped: silently drop
//         // (could log in debug builds)
//         #[cfg(debug_assertions)]
//         if flags.contains(PageFlags::ROM) {
//             log::warn!("Write to ROM: {:06X} = {:02X}", addr, val);
//         }
//     }
//
//     /// Convenience: read two bytes (little-endian)
//     #[inline]
//     pub fn read16(&mut self, addr: u32) -> u16 {
//         let lo = self.read(addr) as u16;
//         let hi = self.read(addr.wrapping_add(1)) as u16;
//         lo | (hi << 8)
//     }
//
//     /// Convenience: write two bytes (little-endian)
//     #[inline]
//     pub fn write16(&mut self, addr: u32, val: u16) {
//         self.write(addr, (val & 0xFF) as u8);
//         self.write(addr.wrapping_add(1), (val >> 8) as u8);
//     }
// }
//
// impl Bus {
//     fn mmio_read(&mut self, addr: u32) -> u8 {
//         let bank = (addr >> 16) as u8;
//         let offset = (addr & 0xFFFF) as u16;
//
//         match (bank, offset) {
//             // PPU registers
//             (0x00..=0x3F, 0x2134..=0x213F) |
//             (0x80..=0xBF, 0x2134..=0x213F) => self.ppu_read(offset),
//
//             // APU ports
//             (0x00..=0x3F, 0x2140..=0x2143) |
//             (0x80..=0xBF, 0x2140..=0x2143) => self.apu_read(offset),
//
//             // CPU I/O registers
//             (0x00..=0x3F, 0x4200..=0x421F) |
//             (0x80..=0xBF, 0x4200..=0x421F) => self.cpu_io_read(offset),
//
//             // DMA registers
//             (0x00..=0x3F, 0x4300..=0x437F) |
//             (0x80..=0xBF, 0x4300..=0x437F) => self.dma_read(offset),
//
//             _ => self.mdr,  // unmapped MMIO returns open bus
//         }
//     }
//
//     fn mmio_write(&mut self, addr: u32, val: u8) {
//         let bank = (addr >> 16) as u8;
//         let offset = (addr & 0xFFFF) as u16;
//
//         match (bank, offset) {
//             (0x00..=0x3F, 0x2100..=0x2133) |
//             (0x80..=0xBF, 0x2100..=0x2133) => self.ppu_write(offset, val),
//
//             (0x00..=0x3F, 0x2140..=0x2143) |
//             (0x80..=0xBF, 0x2140..=0x2143) => self.apu_write(offset, val),
//
//             (0x00..=0x3F, 0x4200..=0x421F) |
//             (0x80..=0xBF, 0x4200..=0x421F) => self.cpu_io_write(offset, val),
//
//             (0x00..=0x3F, 0x4300..=0x437F) |
//             (0x80..=0xBF, 0x4300..=0x437F) => self.dma_write(offset, val),
//
//             _ => {}  // unmapped write: drop
//         }
//     }
//
//
// }
//
// impl Bus {
//     pub fn map_lorom(&mut self, cart: &Cartridge) {
//         let rom_ptr = cart.rom.as_ptr();
//         let rom_size = cart.rom.len();
//
//         // --- WRAM ---
//         // Canonical: $7E0000-$7FFFFF
//         self.map_wram_canonical();
//
//         // Low mirrors: banks $00-$3F and $80-$BF, offsets $0000-$1FFF
//         for bank in 0u32..0x40 {
//             let addr = bank << 16;
//             let addr_hi = (bank + 0x80) << 16;
//             let wram_ptr = self.memory.wram.as_mut_ptr();
//
//             // 8KB = 0x2000 bytes = 0x20 pages
//             self.pages.map_readwrite(addr, wram_ptr, 0x2000);
//             self.pages.map_readwrite(addr_hi, wram_ptr, 0x2000);
//         }
//
//         // --- MMIO ---
//         // $2100-$21FF, $4200-$42FF, $4300-$43FF in all system banks
//         for bank in (0u32..0x40).chain(0x80..0xC0) {
//             let base = bank << 16;
//             self.pages.map_mmio(base | 0x2100, 0x100);
//             self.pages.map_mmio(base | 0x4200, 0x100);
//             self.pages.map_mmio(base | 0x4300, 0x100);
//         }
//
//         // --- ROM ---
//         // Banks $00-$7D: upper 32KB ($8000-$FFFF) of each bank
//         for bank in 0u32..0x7E {
//             if (0x40..0x70).contains(&bank) { continue; } // SRAM region
//
//             let rom_offset = (bank & 0x7F) as usize * 0x8000;
//             if rom_offset >= rom_size { continue; }
//
//             // Wrap ROM if smaller than expected
//             let src = unsafe { rom_ptr.add(rom_offset % rom_size) };
//             let len = 0x8000usize.min(rom_size - (rom_offset % rom_size));
//             let aligned_len = len & !0xFF; // round down to page boundary
//
//             if aligned_len > 0 {
//                 self.pages.map_readonly(
//                     (bank << 16) | 0x8000,
//                     src,
//                     aligned_len,
//                 );
//             }
//         }
//
//         // Mirror ROM banks $00-$7D to $80-$FD
//         for bank in 0u32..0x7E {
//             if (0x40..0x70).contains(&bank) { continue; }
//             self.pages.map_mirror(
//                 (bank + 0x80) << 16 | 0x8000,
//                 bank << 16 | 0x8000,
//                 0x8000,
//             );
//         }
//
//         // --- SRAM ---
//         // Banks $70-$7D, offsets $0000-$7FFF
//         self.map_lorom_sram(cart);
//     }
//
//     fn map_lorom_sram(&mut self, cart: &Cartridge) {
//         if self.memory.sram.is_empty() { return; }
//
//         let sram_ptr = self.memory.sram.as_mut_ptr();
//         let sram_size = self.memory.sram.len();
//
//         for bank in 0x70u32..0x7E {
//             let sram_offset = ((bank - 0x70) as usize * 0x8000) % sram_size;
//             let src = unsafe { sram_ptr.add(sram_offset) };
//             // Only map as much as we have, page-aligned
//             let len = (0x8000usize).min(sram_size - sram_offset) & !0xFF;
//             if len > 0 {
//                 self.pages.map_readwrite((bank << 16), src, len);
//                 // Mirror to $F0-$FD banks
//                 self.pages.map_mirror(
//                     (bank + 0x80) << 16,
//                     bank << 16,
//                     len,
//                 );
//             }
//         }
//     }
//
//     fn map_wram_canonical(&mut self) {
//         let ptr = self.memory.wram.as_mut_ptr();
//         self.pages.map_readwrite(0x7E0000, ptr, 0x10000);
//         self.pages.map_readwrite(0x7F0000, unsafe { ptr.add(0x10000) }, 0x10000);
//     }
// }
//
// impl Bus {
//     pub fn set_sram_enabled(&mut self, enabled: bool, cart: &Cartridge) {
//         for bank in 0x70u32..0x7E {
//             let base_page = (bank << 16) >> 8;
//             let num_pages = 0x80usize; // 32KB = 128 pages
//
//             if enabled {
//                 let sram_ptr = self.memory.sram.as_mut_ptr();
//                 let sram_size = self.memory.sram.len();
//                 let sram_offset = ((bank - 0x70) as usize * 0x8000) % sram_size;
//                 let src = unsafe { sram_ptr.add(sram_offset) };
//
//                 for i in 0..num_pages {
//                     let ptr = unsafe {
//                         NonNull::new_unchecked(src.add(i * PAGE_SIZE))
//                     };
//                     self.pages.read[base_page as usize + i] = Some(ptr);
//                     self.pages.write[base_page as usize + i] = Some(ptr);
//                     self.pages.flags[base_page as usize + i] = PageFlags::empty();
//                 }
//             } else {
//                 for i in 0..num_pages {
//                     self.pages.read[base_page as usize + i] = None;
//                     self.pages.write[base_page as usize + i] = None;
//                     self.pages.flags[base_page as usize + i] = PageFlags::OPEN_BUS;
//                 }
//             }
//         }
//     }
// }

#[cfg(test)]
mod tests {
    use super::*;

    fn make_bus_with_wram() -> (Box<[u8; 0x20000]>, Box<dyn Bus>) {
        let mut wram = Box::new([0u8; 0x20000]);
        // fill with recognizable pattern
        for (i, b) in wram.iter_mut().enumerate() {
            *b = (i & 0xFF) as u8;
        }
        let mut bus = CpuBus::new_no_sram();
        let ptr = wram.as_mut_ptr();
        bus.pages.map_readwrite(0x7E0000, ptr, 0x20000);
        (wram, bus)
    }

    #[test]
    fn test_wram_read() {
        let (mut bus, _wram) = make_bus_with_wram();
        // byte at $7E0042 should be 0x42
        assert_eq!(bus.read(0x7E0042), 0x42);
    }

    #[test]
    fn test_wram_write_read() {
        let (mut bus, _wram) = make_bus_with_wram();
        bus.write(0x7E1000, 0xAB);
        assert_eq!(bus.read(0x7E1000), 0xAB);
    }

    #[test]
    fn test_mirror() {
        let (mut bus, _wram) = make_bus_with_wram();
        // Mirror $7E page to $00 bank low addresses
        bus.pages.map_mirror(0x000000, 0x7E0000, 0x2000);
        bus.write(0x7E0100, 0xCD);
        assert_eq!(bus.read(0x000100), 0xCD);  // mirror reflects write
    }

    #[test]
    fn test_rom_write_ignored() {
        let rom = vec![0x42u8; 0x8000].into_boxed_slice();
        let mut bus = Bus::new_no_sram();
        bus.pages.map_readonly(0x008000, rom.as_ptr(), 0x8000);

        bus.write(0x008000, 0xFF);         // should be ignored
        assert_eq!(bus.read(0x008000), 0x42); // original value unchanged
    }

    #[test]
    fn test_open_bus() {
        let mut bus = Bus::new_no_sram();
        bus.mdr = 0x55;
        bus.pages.unmap(0x400000, 0x100);
        assert_eq!(bus.read(0x400000), 0x55);  // returns MDR
    }

    #[test]
    fn test_read16_crosses_page() {
        let mut wram = Box::new([0u8; 0x20000]);
        wram[0x00FF] = 0x34;
        wram[0x0100] = 0x12;
        let mut bus = Bus::new_no_sram();
        bus.pages.map_readwrite(0x7E0000, wram.as_mut_ptr(), 0x20000);
        assert_eq!(bus.read16(0x7E00FF), 0x1234);
    }
}
