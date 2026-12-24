//! Janelas e teclado no X11 (e no XWayland): o que o Windows faz por `user32`, aqui é pedido ao gerenciador de
//! janelas pelas convenções EWMH. Sem tela X (ou sem gerenciador) tudo vira "não fez nada".
use std::sync::OnceLock;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, MapState, Window, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

pub const ADD: u32 = 1;
pub const REMOVE: u32 = 0;

pub struct X {
    conn: RustConnection,
    root: Window,
    pub width: i32,
    pub height: i32,
}

pub fn x() -> Option<&'static X> {
    static X11: OnceLock<Option<X>> = OnceLock::new();
    X11.get_or_init(|| {
        let (conn, n) = x11rb::connect(None).ok()?;
        let s = &conn.setup().roots[n];
        let (root, width, height) = (s.root, s.width_in_pixels as i32, s.height_in_pixels as i32);
        Some(X {
            conn,
            root,
            width,
            height,
        })
    })
    .as_ref()
}

impl X {
    fn atom(&self, name: &str) -> Atom {
        let reply = self
            .conn
            .intern_atom(false, name.as_bytes())
            .ok()
            .and_then(|c| c.reply().ok());
        reply.map_or(0, |r| r.atom)
    }

    fn list(&self, w: Window, name: &str) -> Vec<u32> {
        let reply = self
            .conn
            .get_property(false, w, self.atom(name), AtomEnum::ANY, 0, 4096)
            .ok()
            .and_then(|c| c.reply().ok());
        reply.and_then(|r| Some(r.value32()?.collect())).unwrap_or_default()
    }

    /// Pede algo ao gerenciador de janelas.
    fn ask(&self, w: Window, message: &str, data: [u32; 5]) {
        let event = ClientMessageEvent::new(32, w, self.atom(message), data);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = self.conn.send_event(false, self.root, mask, event);
        let _ = self.conn.flush();
    }

    /// Janelas de programas, da mais funda para a que está mais à frente.
    pub fn stacking(&self) -> Vec<Window> {
        self.list(self.root, "_NET_CLIENT_LIST_STACKING")
    }

    pub fn pid_of(&self, w: Window) -> u32 {
        self.list(w, "_NET_WM_PID").first().copied().unwrap_or(0)
    }

    pub fn visible(&self, w: Window) -> bool {
        let attrs = self.conn.get_window_attributes(w).ok().and_then(|c| c.reply().ok());
        attrs.is_some_and(|a| a.map_state == MapState::VIEWABLE)
    }

    /// (x, y, largura, altura) na tela.
    pub fn rect(&self, w: Window) -> Option<(i32, i32, i32, i32)> {
        let g = self.conn.get_geometry(w).ok()?.reply().ok()?;
        let p = self.conn.translate_coordinates(w, self.root, 0, 0).ok()?.reply().ok()?;
        Some((p.dst_x.into(), p.dst_y.into(), g.width.into(), g.height.into()))
    }

    pub fn covers_screen(&self, w: Window) -> bool {
        self.rect(w)
            .is_some_and(|(x, y, wd, h)| x <= 0 && y <= 0 && x + wd >= self.width && y + h >= self.height)
    }

    pub fn has_state(&self, w: Window, state: &str) -> bool {
        self.list(w, "_NET_WM_STATE").contains(&self.atom(state))
    }

    pub fn set_state(&self, w: Window, action: u32, state: &str) {
        self.ask(w, "_NET_WM_STATE", [action, self.atom(state), 0, 2, 0]);
    }

    /// Traz para a frente e dá o teclado (pedido como "painel", que o gerenciador atende mesmo sem ter o foco).
    pub fn activate(&self, w: Window) {
        let _ = self.conn.map_window(w);
        self.ask(w, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
    }

    pub fn active(&self) -> Option<Window> {
        self.list(self.root, "_NET_ACTIVE_WINDOW")
            .first()
            .copied()
            .filter(|&w| w != 0)
    }

    pub fn iconify(&self, w: Window) {
        self.ask(w, "WM_CHANGE_STATE", [3, 0, 0, 0, 0]);
    }

    pub fn warp_to_corner(&self) {
        let (x, y) = ((self.width - 1) as i16, (self.height - 1) as i16);
        let _ = self.conn.warp_pointer(x11rb::NONE, self.root, 0, 0, 0, 0, x, y);
        let _ = self.conn.flush();
    }

    /// Código físico da tecla que produz `keysym`.
    fn keycode(&self, keysym: u32) -> Option<u8> {
        let setup = self.conn.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let map = self
            .conn
            .get_keyboard_mapping(first, last - first + 1)
            .ok()?
            .reply()
            .ok()?;
        let per = map.keysyms_per_keycode as usize;
        let i = map.keysyms.chunks(per).position(|c| c.contains(&keysym))?;
        Some(first + i as u8)
    }

    /// Quais das teclas estão apertadas agora, mesmo com outra janela na frente.
    pub fn keys_down(&self, keysyms: &[u32]) -> Vec<bool> {
        let Some(map) = self.conn.query_keymap().ok().and_then(|c| c.reply().ok()) else {
            return vec![false; keysyms.len()];
        };
        keysyms
            .iter()
            .map(|&s| {
                self.keycode(s)
                    .is_some_and(|k| map.keys[(k / 8) as usize] & (1 << (k % 8)) != 0)
            })
            .collect()
    }

    pub fn fake_key(&self, keysym: u32, down: bool) {
        let Some(code) = self.keycode(keysym) else { return };
        let kind = if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT };
        let _ = self.conn.xtest_fake_input(kind, code, 0, self.root, 0, 0, 0);
        let _ = self.conn.flush();
    }
}
