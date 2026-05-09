pub struct Scheduler {
    pub cpu_next: u64,
    pub ppu_next: u64,
    pub apu_next: u64,
}

impl Scheduler {
    pub fn next_component(&self) -> Component {
        if self.cpu_next <= self.ppu_next && self.cpu_next <= self.apu_next {
            Component::Cpu
        } else if self.ppu_next <= self.apu_next {
            Component::Ppu
        } else {
            Component::Apu
        }
    }
}

pub enum Component { Cpu, Ppu, Apu }
