use std::io::{self, Write};

/// Minimal 16550A UART emulation mapped at x86 I/O ports 0x3F8..=0x3FF (COM1).
pub struct Serial16550 {
    pub ier: u8,
    pub lcr: u8,
    pub mcr: u8,
    pub scr: u8,
    pub dll: u8,
    pub dlh: u8,
    pub output_log: Vec<u8>,
}

impl Default for Serial16550 {
    fn default() -> Self {
        Self {
            ier: 0,
            lcr: 0x03, // 8N1
            mcr: 0,
            scr: 0,
            dll: 0x01,
            dlh: 0x00,
            output_log: Vec::new(),
        }
    }
}

impl Serial16550 {
    pub const COM1_BASE: u16 = 0x3F8;

    pub fn is_com1(port: u16) -> bool {
        (Self::COM1_BASE..=Self::COM1_BASE + 7).contains(&port)
    }

    pub fn read_port(&mut self, port: u16) -> u8 {
        let offset = port.wrapping_sub(Self::COM1_BASE);
        let dlab = (self.lcr & 0x80) != 0;
        match offset {
            0 if dlab => self.dll,
            1 if dlab => self.dlh,
            0 => 0,     // RBR (no rx data yet)
            1 => self.ier,
            2 => 0xC1,  // IIR: FIFO enabled, no pending interrupt
            3 => self.lcr,
            4 => self.mcr,
            5 => 0x60,  // LSR: THR empty (0x20) | Transmitter empty (0x40)
            6 => 0xB0,  // MSR: CTS | DSR | DCD
            7 => self.scr,
            _ => 0xFF,
        }
    }

    pub fn write_port(&mut self, port: u16, val: u8) {
        let offset = port.wrapping_sub(Self::COM1_BASE);
        let dlab = (self.lcr & 0x80) != 0;
        match offset {
            0 if dlab => self.dll = val,
            1 if dlab => self.dlh = val,
            0 => {
                self.output_log.push(val);
                let _ = io::stdout().write_all(&[val]);
                let _ = io::stdout().flush();
            }
            1 => self.ier = val,
            2 => {} // FCR
            3 => self.lcr = val,
            4 => self.mcr = val,
            7 => self.scr = val,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_serial_lsr_and_tx() {
        let mut uart = Serial16550::default();
        assert_eq!(uart.read_port(0x3F8 + 5) & 0x60, 0x60);
        uart.write_port(0x3F8, b'N');
        uart.write_port(0x3F8, b'o');
        uart.write_port(0x3F8, b'x');
        assert_eq!(uart.output_log, b"Nox");
    }
}
