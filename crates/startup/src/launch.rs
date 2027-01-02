//! What the event that opens a Mac app says about who opened it. The values are those of Apple's
//! `AERegistry.h`.

const OPEN_APPLICATION: u32 = u32::from_be_bytes(*b"oapp");
const AS_LOGIN_ITEM: u32 = u32::from_be_bytes(*b"lgit");

pub(crate) fn is_login_item(event: u32, data: Option<u32>) -> bool {
    event == OPEN_APPLICATION && data == Some(AS_LOGIN_ITEM)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_opening_marked_as_a_login_item_counts() {
        let code = |text: &[u8; 4]| u32::from_be_bytes(*text);
        assert!(is_login_item(code(b"oapp"), Some(code(b"lgit"))));
        assert!(!is_login_item(code(b"oapp"), None));
        assert!(!is_login_item(code(b"oapp"), Some(code(b"svit"))));
        assert!(!is_login_item(code(b"rapp"), Some(code(b"lgit"))));
    }
}
