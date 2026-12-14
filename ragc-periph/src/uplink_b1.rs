//! yaUplinkBlock1 DSKY-keycode uplink core.
//!
//! Literal transcription of the deterministic core of the pinned stock
//! `yaUplinkBlock1/yaUplinkBlock1.c` (VirtualAGC baseline): the
//! ASCII→Block-1-DSKY-keycode mapping from `main()` (stock lines 181-204)
//! and the `OutputKeycode()` channel-41 word encoding
//! `Keycode | ((Keycode ^ 037) << 5) | (Keycode << 10)` (stock line 86).
//!
//! The ncurses screen API is compile-time-only in stock (`--batch` mode
//! never touches it); the golden runs the batch path.  Differential
//! goldens: `tests/golden/uplink_b1_basic.*` vs the stock-linked oracle
//! `oracle/uplink_b1_probe.c`.

/// Default server port (stock `Portnum = 19675`).
pub const DEFAULT_PORT: u16 = 19675;

/// Stock `OutputKeycode()` encoding for the Block-1 DSKY channel-41 word.
/// The stock `Keycode &= 037` masking happens here, matching stock.
pub fn encode_keycode(keycode: u8) -> u16 {
    let kc = (keycode & 0o37) as u16;
    kc | ((kc ^ 0o37) << 5) | (kc << 10)
}

/// Stock `main()` ASCII→keycode map (stock lines 181-204).  `None` means
/// the character is skipped with `continue` (but still echoed).
pub fn keycode_of(c: u8) -> Option<u8> {
    match c {
        b' ' => Some(0o00),
        b'0' => Some(0o20),
        b'1'..=b'9' => Some(c - b'0'),
        b'v' => Some(0o21),
        b'r' => Some(0o22),
        b'k' => Some(0o31),
        b'+' => Some(0o32),
        b'-' => Some(0o33),
        b'\n' => Some(0o34),
        b'c' => Some(0o36),
        b'n' => Some(0o37),
        _ => None,
    }
}

/// Events on the batch-mode stdout/socket stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UplinkEvent {
    /// stdin character echoed via `putchar(c)`.
    Echo(u8),
    /// `CallSocket()` re/dial attempt; payload is the port, return value
    /// supplied by the caller's shim.
    Dial(u16),
    /// Stock `CONNECTED` banner after a successful dial.
    Connected,
    /// `FormIoPacket(041, encoded)` sent to yaAGCb1.
    Io { channel: u16, value: u16 },
}

/// Port of the stock client connection state (`ServerSocket`).
pub struct UplinkBlock1 {
    server_socket: i32,
    port: u16,
}

impl UplinkBlock1 {
    pub fn new() -> Self {
        UplinkBlock1 {
            server_socket: -1,
            port: DEFAULT_PORT,
        }
    }

    /// Stock `main()` initial dial (stock lines 157-164), done BEFORE the
    /// stdin loop; the in-loop re-dial in `feed` only fires if this left
    /// the socket down.
    pub fn connect<F: FnMut(UplinkEvent)>(
        &mut self,
        mut call_socket: impl FnMut(u16) -> i32,
        mut ev: F,
    ) {
        if self.server_socket == -1 {
            ev(UplinkEvent::Dial(self.port));
            self.server_socket = call_socket(self.port);
            if self.server_socket != -1 {
                ev(UplinkEvent::Connected);
            }
        }
    }

    /// One stdin character through the stock batch loop (stock lines
    /// 165-219): echo, map, dial-if-needed, `OutputKeycode`.
    /// `call_socket` stands in for the stock `CallSocket()` shim.
    pub fn feed<F: FnMut(UplinkEvent)>(
        &mut self,
        c: u8,
        mut call_socket: impl FnMut(u16) -> i32,
        mut ev: F,
    ) {
        // Stock echoes every character before mapping it.
        ev(UplinkEvent::Echo(c));
        let newc = match keycode_of(c) {
            Some(k) => k,
            None => return, // stock `continue`
        };
        if self.server_socket == -1 {
            // Stock dials before OutputKeycode; the Dial event lets the
            // consumer reproduce the shim's "CONNECT %d" print ordering.
            ev(UplinkEvent::Dial(self.port));
            self.server_socket = call_socket(self.port);
            if self.server_socket != -1 {
                ev(UplinkEvent::Connected);
            }
        }
        if self.server_socket != -1 {
            ev(UplinkEvent::Io {
                channel: 0o41,
                value: encode_keycode(newc),
            });
        }
    }

    pub fn set_server_socket(&mut self, fd: i32) {
        self.server_socket = fd;
    }

    pub fn server_socket(&mut self) -> i32 {
        self.server_socket
    }

    pub fn set_port(&mut self, port: u16) {
        self.port = port;
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Default for UplinkBlock1 {
    fn default() -> Self {
        Self::new()
    }
}
