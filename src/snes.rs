use crate::cart::Cartridge;
use crate::bus::Bus;
use crate::ppu::Ppu;
use crate::cpu::Cpu;
use crate::apu::{Apu, ApuPorts};
use crate::dma::Dma;
use crate::constants::{CYCLES_PER_FRAME, PPU_DOT_CLOCKS, SPC_STEP_CYCLES};
use crate::scheduler::{Component, Scheduler};

/// Registers that the CPU, DMA, and interrupt system share
pub struct IoRegisters {
    // Interrupt control
    pub nmitimen: u8, // $4200
    pub rdnmi: u8,    // $4210 — NMI flag + PPU version
    pub timeup: u8,   // $4211 — IRQ flag
    pub hvbjoy: u8,   // $4212 — H/V blank and joypad status

    // Multiplication / division
    pub wrmpya: u8,   // $4202
    pub wrmpyb: u8,   // $4203
    pub wrdivl: u8,   // $4204
    pub wrdivh: u8,   // $4205
    pub wrdivb: u8,   // $4206
    pub rddivl: u8,   // $4214
    pub rddivh: u8,   // $4215
    pub rdmpyl: u8,   // $4216
    pub rdmpyh: u8,   // $4217

    // Joypad
    pub joy1l: u8,   // $4218
    pub joy1h: u8,   // $4219
    pub joy2l: u8,   // $421A
    pub joy2h: u8,   // $421B

    // Pending flags
    pub nmi_pending: bool,
    pub irq_pending: bool,
}

pub struct Snes {
    pub cpu: Cpu,
    pub ppu: Ppu,
    pub apu: Apu,
    pub apu_ports: ApuPorts,
    pub dma: Dma,
    pub bus: Box<dyn Bus>,
    pub io: IoRegisters,
    pub cart: Cartridge,
    pub scheduler: Scheduler,

    // Scheduler: next master-cycle each component needs to run
    sched_cpu: u64,
    sched_ppu: u64,
    sched_apu: u64,

    pub master_cycles: u64,
}

impl Snes {
    pub fn new(cart: Cartridge) -> Self {
        Self {
            cpu: Cpu::new(),
            ppu: Ppu::new(),
            apu: Apu::new(),
            apu_ports: Default::default(),
            dma: Dma {},
            bus: (),
            io: IoRegisters {},
            cart,
            scheduler: Scheduler {},
            sched_cpu: 0,
            sched_ppu: 0,
            sched_apu: 0,
            master_cycles: 0,
        }
    }
    
    pub fn run_frame(&mut self) {
        let frame_end = self.master_cycles + CYCLES_PER_FRAME;
        while self.master_cycles < frame_end {
            match self.scheduler.next_component() {
                Component::Cpu => {
                    let cycles = self.cpu.step(&mut self.cpu_to_ppu, &mut self.cpu_to_apu, &self.cart, &mut self.wram);
                    self.scheduler.cpu_next += cycles as u64;
                }
                Component::Ppu => {
                    let events = self.ppu.step_dot(&mut self.ppu_to_cpu);
                    self.scheduler.ppu_next += PPU_DOT_CLOCKS;
                }
                Component::Apu => {
                    self.apu.step(&mut self.apu_to_cpu);
                    self.scheduler.apu_next += SPC_STEP_CYCLES;
                }
            }
            self.master_cycles = self.scheduler.cpu_next
                .min(self.scheduler.ppu_next)
                .min(self.scheduler.apu_next);
        }
    }
}
