/// Cartridge ROM and metadata.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapperType {
    LoRom,
    HiRom,
    // ExHiRom, Sa1, SuperFx, etc. — add as needed
}

pub struct Cartridge {
    pub rom: Box<[u8]>,
    pub title: String,
    pub mapper: MapperType,
    pub sram_size: usize,
}

impl Cartridge {
    /// Load a raw ROM image, auto-detecting the header and mapper.
    pub fn load(data: Vec<u8>) -> Result<Self, &'static str> {
        // SMC headers add 512 bytes — strip if present
        let data = if data.len() % 1024 == 512 {
            data[512..].to_vec()
        } else {
            data
        };

        if data.len() < 0x8000 {
            return Err("ROM too small");
        }

        // Detect LoROM vs HiROM by scoring each header location
        let lorom_score = score_header(&data, 0x7FC0);
        let hirom_score = score_header(&data, 0xFFC0);

        let (mapper, header_base) = if hirom_score > lorom_score {
            (MapperType::HiRom, 0xFFC0usize)
        } else {
            (MapperType::LoRom, 0x7FC0usize)
        };

        let title = std::str::from_utf8(&data[header_base..header_base + 21])
            .unwrap_or("Unknown")
            .trim()
            .to_string();

        // SRAM size: byte at header+0x18, value = 1 << n KB (0 = no SRAM)
        let sram_shift = data[header_base + 0x18];
        let sram_size = if sram_shift == 0 { 0 } else { 1024 << sram_shift as usize };

        Ok(Self {
            rom: data.into_boxed_slice(),
            title,
            mapper,
            sram_size,
        })
    }
}

/// Heuristic score for a SNES header at a given offset.
fn score_header(data: &[u8], base: usize) -> i32 {
    if base + 0x20 > data.len() { return -100; }

    let mut score = 0i32;

    // Map mode byte
    let map_mode = data[base + 0x15];
    if map_mode & 0xEF == 0x20 { score += 2; } // LoROM
    if map_mode & 0xEF == 0x21 { score += 2; } // HiROM

    // ROM type
    let rom_type = data[base + 0x16];
    if rom_type <= 0x08 { score += 1; }

    // ROM size: 1 << n KB; realistic range 6–12 (64KB–4MB)
    let rom_size = data[base + 0x17];
    if (6..=12).contains(&rom_size) { score += 1; }

    // Checksum complement + checksum should XOR to $FFFF
    let complement = (data[base + 0x1C] as u16) | ((data[base + 0x1D] as u16) << 8);
    let checksum = (data[base + 0x1E] as u16) | ((data[base + 0x1F] as u16) << 8);
    if complement ^ checksum == 0xFFFF { score += 4; }

    // Title should be printable ASCII
    if data[base..base + 21].iter().all(|&b| b == 0x20 || b.is_ascii_graphic()) {
        score += 1;
    }

    score
}
