use core::ops::RangeInclusive;

// Master clock: 21.477272 MHz (NTSC)
pub const MASTER_CLOCK_NTSC: u64 = 21_477_272;
// CPU clock: master / 6 (fast ROM) or master / 8 (slow ROM)
pub const CPU_CYCLES_SLOW: u64 = 8;
pub const CPU_CYCLES_FAST: u64 = 6;
// PPU dot: master / 4
pub const PPU_DOT_CLOCKS: u64 = 4;
// SPC700: 1.024 MHz = master * 1024000 / 21477272
pub const SPC_CLOCK_NUM: u64 = 1_024_000;
pub const SPC_CLOCK_DEN: u64 = MASTER_CLOCK_NTSC;
pub const SPC_STEP_CYCLES: u64 = 16;

pub const MMIO_PPU_READ_RANGE: RangeInclusive<u16> = 0x2134..=0x213F;
pub const MMIO_PPU_WRITE_RANGE: RangeInclusive<u16> = 0x2100..=0x2133;

pub const SPC_IPL: [u8;64] = [0xCD, 0xEF, 0xBD, 0xE8, 0x00, 0xC6, 0x1D, 0xD0, 0xFC, 0x8F, 0xAA, 0xF4, 0x8F, 0xBB, 0xF5,
    0x78, 0xCC, 0xF4, 0xD0, 0xFB, 0x2F, 0x19, 0xEB, 0xF4, 0xD0, 0xFC, 0x7E, 0xF4, 0xD0, 0x0B, 0xE4, 0xF5, 0xCB, 0xF4,
    0xD7, 0x00, 0xFC, 0xD0, 0xF3, 0xAB, 0x01, 0x10, 0xEF, 0x7E, 0xF4, 0x10, 0xEB, 0xBA, 0xF6, 0xDA, 0x00, 0xBA, 0xF4,
    0xC4, 0xF4, 0xDD, 0x5D, 0xD0, 0xDB, 0x1F, 0x00, 0x00, 0xC0, 0xFF];

//Boot ROM Disassembly
// 
//   FFC0 CD EF        mov  x,EF           ;\
//   FFC2 BD           mov  sp,x           ; zerofill RAM at [0001h..00EFh]
//   FFC3 E8 00        mov  a,00           ; (ie. excluding I/O Ports at F0h..FFh)
//                    @@zerofill_lop:      ; (though [00h..01h] destroyed below)
//   FFC5 C6           mov  [x],a          ; (also sets stacktop to 01EFh, kinda
//   FFC6 1D           dec  x              ; messy, nicer would be stacktop 01FFh)
//   FFC7 D0 FC        jnz  @@zerofill_lop ;/
//   FFC9 8F AA F4     mov  [F4],AA        ;\notify Main CPU that APU is ready
//   FFCC 8F BB F5     mov  [F5],BB        ;/for communication
//                    @@wait_for_cc:       ;\
//   FFCF 78 CC F4     cmp  [F4],CC        ; wait for initial "kick" value
//   FFD2 D0 FB        jnz  @@wait_for_cc  ;/
//   FFD4 2F 19        jr   main
//                    ;---
//                    @@transfer_data:
//                    @@wait_for_00:                               ;\
//   FFD6 EB F4        mov  y,[F4]     ;index (should become 0)    ;
//   FFD8 D0 FC        jnz  @@wait_for_00                          ;/
//                    @@transfer_lop:
//   FFDA 7E F4        cmp  y,[F4]
//   FFDC D0 0B        jnz  FFE9          ------->
//   FFDE E4 F5        mov  a,[F5]     ;get data
//   FFE0 CB F4        mov  [F4],y     ;ack data
//   FFE2 D7 00        mov  [[00]+y],a ;store data
//   FFE4 FC           inc  y          ;addr lsb
//   FFE5 D0 F3        jnz  @@transfer_lop
//   FFE7 AB 01        inc  [01]       ;addr msb
//                    @@
//   FFE9 10 EF        jns  @@transfer_lop     ;strange...
//   FFEB 7E F4        cmp  y,[F4]
//   FFED 10 EB        jns  @@transfer_lop
//                    ;- - -
//                    main:
//   FFEF BA F6        movw ya,[F6]                ;\copy transfer (or entrypoint)
//   FFF1 DA 00        movw [00],ya    ;addr       ;/address to RAM at [0000h]
//   FFF3 BA F4        movw ya,[F4]    ;cmd:kick
//   FFF5 C4 F4        mov  [F4],a     ;ack kick
//   FFF7 DD           mov  a,y        ;cmd
//   FFF8 5D           mov  x,a        ;cmd
//   FFF9 D0 DB        jnz  @@transfer_data
//   FFFB 1F 00 00     jmp  [0000+x]   ;in: A=0, X=0, Y=0, SP=EFh, PSW=02h
//                    ;---
//   FFFE C0 FF        dw   FFC0  ;reset vector

// NTSC frame timing
pub const DOTS_PER_SCANLINE: u32 = 341; // 340 visible + 1 pre-render dot
pub const SCANLINES_PER_FRAME: u32 = 262;
pub const CYCLES_PER_FRAME: u64 =
    DOTS_PER_SCANLINE as u64 * SCANLINES_PER_FRAME as u64 * PPU_DOT_CLOCKS;
