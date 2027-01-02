//! QR codes that a phone can scan from the screen.

use std::sync::Arc;

/// Longer text makes the squares too small for a phone to read from a screen.
pub const MAX_BYTES: usize = 600;

#[derive(Clone, PartialEq, Eq)]
pub struct Qr {
    /// Squares on each side, without the white border.
    pub size: u8,
    dark: Vec<bool>,
}

// The text can be a password.
impl std::fmt::Debug for Qr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Qr").field("size", &self.size).finish_non_exhaustive()
    }
}

impl Qr {
    pub fn dark(&self, x: u8, y: u8) -> bool {
        x < self.size && y < self.size && self.dark[usize::from(y) * usize::from(self.size) + usize::from(x)]
    }

    pub fn squares(&self) -> &[bool] { &self.dark }
}

pub fn encode(text: &str) -> Option<Arc<Qr>> {
    if text.trim().is_empty() || text.len() > MAX_BYTES { return None; }
    let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Low).ok()?;
    let side = code.size();
    let dark = (0..side).flat_map(|y| (0..side).map(move |x| (x, y))).map(|(x, y)| code.get_module(x, y)).collect();
    Some(Arc::new(Qr { size: u8::try_from(side).ok()?, dark }))
}

/// What the camera of a phone reads as a network to join. An empty password is an open network.
pub fn wifi(name: &str, password: &str) -> String {
    let escape = |s: &str| {
        s.chars().fold(String::with_capacity(s.len()), |mut out, c| {
            if matches!(c, '\\' | ';' | ',' | ':' | '"') { out.push('\\'); }
            out.push(c);
            out
        })
    };
    if password.is_empty() { return format!("WIFI:T:nopass;S:{};;", escape(name)); }
    format!("WIFI:T:WPA;S:{};P:{};;", escape(name), escape(password))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_keeps_its_special_characters() {
        assert_eq!(wifi("Quán; cà phê", r#"a\b:"c",d"#), r#"WIFI:T:WPA;S:Quán\; cà phê;P:a\\b\:\"c\"\,d;;"#);
        assert_eq!(wifi("Open", ""), "WIFI:T:nopass;S:Open;;");
    }

    #[test]
    fn only_text_a_phone_can_read_becomes_a_code() {
        assert!(encode(" \n").is_none());
        assert!(encode(&"a".repeat(MAX_BYTES + 1)).is_none());
        let code = encode("https://example.org").unwrap();
        // The corner squares every reader looks for.
        assert!(code.dark(0, 0) && !code.dark(1, 1) && code.dark(3, 3) && !code.dark(7, 7));
        assert!(!code.dark(code.size, 0));
        assert!(!format!("{code:?}").contains("true"));
    }
}
