//! # Safety invariants for PageTable
//!
//! 1. All pointers stored in `read` and `write` point into allocations
//!    owned by `SystemMemory` or `Cartridge`, both of which must outlive
//!    the `Bus` that owns this `PageTable`.
//!
//! 2. Pointers in `read` that have `PageFlags::ROM` set are derived from
//!    `*const u8` and are never written through.
//!
//! 3. `map_*` methods must only be called with page-aligned addresses and
//!    lengths. The asserts in each method enforce this in debug builds.
//!
//! 4. After any call to `set_sram_enabled` or other remapping functions,
//!    the old pointers for those pages are no longer valid and must not
//!    be used. Since remapping immediately overwrites the table entries,
//!    this is safe as long as no other reference to those entries exists —
//!    which is guaranteed because `PageTable` is not `Sync`.
use std::ptr::NonNull;

pub struct SystemMemory {
    pub wram: Box<[u8; 0x20000]>,   // 128KB
    pub sram: Box<[u8]>,            // variable size, cart-dependent
    // ROM is owned by Cartridge, not here
}

impl SystemMemory {
    pub fn new(sram_size: usize) -> Self {
        Self {
            wram: Box::new([0u8; 0x20000]),
            sram: vec![0u8; sram_size].into_boxed_slice(),
        }
    }
}

// 24-bit address space: 256 banks × 256 pages of 256 bytes each
pub const PAGE_SIZE: usize = 0x100;
const PAGE_COUNT: usize = 0x10000;  // 65536 pages total

bitflags::bitflags! {
    #[derive(Clone, Copy)]
    pub struct PageFlags: u8 {
        const MMIO      = 0x01;
        const ROM       = 0x02;  // read-only; writes silently dropped
        const OPEN_BUS  = 0x04;  // unmapped; reads return MDR
    }
}

pub struct PageTable {
    // null = not directly mapped (check flags for why)
    pub read: Box<[Option<NonNull<u8>>; PAGE_COUNT]>,
    pub write: Box<[Option<NonNull<u8>>; PAGE_COUNT]>,
    pub flags: Box<[PageFlags; PAGE_COUNT]>,
}

// SAFETY: We only store pointers into Box<[u8]> allocations that
// outlive the PageTable. The emulator's Bus enforces this.
unsafe impl Send for PageTable {}

impl PageTable {
    pub fn new() -> Self {
        // SAFETY: Box::new for large arrays needs indirection to avoid stack overflow
        Self {
            read: unsafe {
                let ptr = Box::new_zeroed().assume_init();
                ptr
            },
            write: unsafe {
                let ptr = Box::new_zeroed().assume_init();
                ptr
            },
            flags: unsafe {
                Box::new_zeroed().assume_init()
            },
        }
    }

    /// Map a read-write region. `base` must outlive this PageTable.
    /// Both `addr` and `len` must be page-aligned (multiples of 0x100).
    pub fn map_readwrite(&mut self, addr: u32, base: *mut u8, len: usize) {
        assert_eq!(addr as usize % PAGE_SIZE, 0, "addr must be page-aligned");
        assert_eq!(len % PAGE_SIZE, 0, "len must be page-aligned");

        let start_page = (addr >> 8) as usize;
        let num_pages = len / PAGE_SIZE;

        for i in 0..num_pages {
            let ptr = unsafe {
                NonNull::new_unchecked(base.add(i * PAGE_SIZE))
            };
            self.read[start_page + i] = Some(ptr);
            self.write[start_page + i] = Some(ptr);
            self.flags[start_page + i] = PageFlags::empty();
        }
    }

    /// Map a read-only region (ROM). Write table entries stay null.
    pub fn map_readonly(&mut self, addr: u32, base: *const u8, len: usize) {
        assert_eq!(addr as usize % PAGE_SIZE, 0);
        assert_eq!(len % PAGE_SIZE, 0);

        let start_page = (addr >> 8) as usize;
        let num_pages = len / PAGE_SIZE;

        for i in 0..num_pages {
            let ptr = unsafe {
                // Cast to *mut for storage but we never write through it
                NonNull::new_unchecked(base.add(i * PAGE_SIZE) as *mut u8)
            };
            self.read[start_page + i] = Some(ptr);
            self.write[start_page + i] = None;
            self.flags[start_page + i] = PageFlags::ROM;
        }
    }

    /// Map a region as MMIO — neither read nor write table gets a pointer.
    pub fn map_mmio(&mut self, addr: u32, len: usize) {
        assert_eq!(addr as usize % PAGE_SIZE, 0);
        assert_eq!(len % PAGE_SIZE, 0);

        let start_page = (addr >> 8) as usize;
        let num_pages = len / PAGE_SIZE;

        for i in 0..num_pages {
            self.read[start_page + i] = None;
            self.write[start_page + i] = None;
            self.flags[start_page + i] = PageFlags::MMIO;
        }
    }

    /// Mirror: copy page entries from source range to destination range.
    pub fn map_mirror(&mut self, dest: u32, src: u32, len: usize) {
        assert_eq!(dest as usize % PAGE_SIZE, 0);
        assert_eq!(src as usize % PAGE_SIZE, 0);
        assert_eq!(len % PAGE_SIZE, 0);

        let dest_page = (dest >> 8) as usize;
        let src_page = (src >> 8) as usize;
        let num_pages = len / PAGE_SIZE;

        for i in 0..num_pages {
            self.read[dest_page + i] = self.read[src_page + i];
            self.write[dest_page + i] = self.write[src_page + i];
            self.flags[dest_page + i] = self.flags[src_page + i];
        }
    }

    /// Unmap a region (open bus).
    pub fn unmap(&mut self, addr: u32, len: usize) {
        let start_page = (addr >> 8) as usize;
        let num_pages = len / PAGE_SIZE;

        for i in 0..num_pages {
            self.read[start_page + i] = None;
            self.write[start_page + i] = None;
            self.flags[start_page + i] = PageFlags::OPEN_BUS;
        }
    }
}
