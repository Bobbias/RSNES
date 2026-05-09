// When you go multithreaded, swap VecDeque for crossbeam_channel::unbounded() or a lock-free queue
// the call sites don't change because the interface is the same.

#[derive(Debug, Clone)]
pub enum PpuEvent {
    RegWrite { cycle: u64, reg: u8, val: u8 },
    OamWrite { cycle: u64, addr: u16, val: u8 },
    CgramWrite { cycle: u64, addr: u8, val: u8 },
    VramWrite { cycle: u64, addr: u16, val: u8 },
}

#[derive(Debug, Clone)]
pub enum CpuEvent {
    Nmi,
    Irq,
    HblankStart { scanline: u16 },
    VblankStart,
}

#[derive(Debug, Clone)]
pub enum ApuPortWrite {
    Write { cycle: u64, port: u8, val: u8 },
}

pub struct EventQueue<T> {
    inner: std::collections::VecDeque<T>,
}

impl<T> EventQueue<T> {
    pub fn push(&mut self, event: T) {
        self.inner.push_back(event);
    }
    pub fn drain_until(&mut self, cycle: u64) -> impl Iterator<Item=T> + '_
    where
        T: HasCycle
    {
        // drain events whose cycle <= current
        todo!()
    }
}
