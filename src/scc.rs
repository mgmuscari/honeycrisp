//! Zilog Z8530 SCC (sheet 4): two serial channels to the DIN-8 ports.
//! Register-pointer protocol, RR0 status and transmit from the Z8530
//! datasheet. Characters sent go to `tx` (printer/modem stand-in).
//! NOT-FROM-SCHEMATIC: the $C038-$C03B address assignment (B cmd, A cmd,
//! B data, A data).

#[derive(Default, Clone)]
pub struct Channel {
    pub wr: [u8; 16],
    ptr: u8,
    pub tx: Vec<u8>,
    pub rx: std::collections::VecDeque<u8>,
}

impl Channel {
    pub fn write_cmd(&mut self, v: u8) {
        if self.ptr == 0 {
            let reg = v & 7 | if (v >> 3) & 7 == 1 { 8 } else { 0 };
            self.wr[0] = v;
            if reg != 0 { self.ptr = reg; }
        } else {
            self.wr[self.ptr as usize] = v;
            self.ptr = 0;
        }
    }

    pub fn read_cmd(&mut self) -> u8 {
        let r = std::mem::take(&mut self.ptr);
        match r {
            // RR0: Tx buffer empty, CTS, DCD; Rx char available.
            0 => 0x2C | !self.rx.is_empty() as u8,
            1 => 0x01, // all sent
            _ => self.wr[r as usize],
        }
    }

    pub fn write_data(&mut self, v: u8) {
        self.tx.push(v);
    }

    pub fn read_data(&mut self) -> u8 {
        self.rx.pop_front().unwrap_or(0)
    }
}

#[derive(Default)]
pub struct Scc {
    pub a: Channel,
    pub b: Channel,
}

impl Scc {
    pub fn read(&mut self, reg: u16) -> u8 {
        match reg & 3 {
            0 => self.b.read_cmd(),
            1 => self.a.read_cmd(),
            2 => self.b.read_data(),
            _ => self.a.read_data(),
        }
    }

    pub fn write(&mut self, reg: u16, v: u8) {
        match reg & 3 {
            0 => self.b.write_cmd(v),
            1 => self.a.write_cmd(v),
            2 => self.b.write_data(v),
            _ => self.a.write_data(v),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_selects_register_then_returns_to_zero() {
        let mut c = Channel::default();
        c.write_cmd(0x05);
        c.write_cmd(0x68);
        assert_eq!(c.wr[5], 0x68);
        assert_eq!(c.read_cmd() & 0x04, 0x04, "RR0 Tx empty");
        c.write_cmd(0x0C | 0x08); // point high: WR12
        c.write_cmd(0x0A);
        assert_eq!(c.wr[12], 0x0A);
    }
}
