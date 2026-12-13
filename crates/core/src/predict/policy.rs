//! Host-side token policy. These rules decide what may be corrected or
//! learned at all; they are independent of the typing core.

/// Tokens that look like code, paths, URLs, identifiers, versions or flags
/// are never auto-corrected and never learned automatically.
pub fn is_protected(token: &str) -> bool {
    is_protected_with_caps(token, false)
}

/// Caps Lock expresses uppercase prose, so it does not by itself make a
/// word an acronym. All other identifier/path guards still apply.
pub fn is_protected_with_caps(token: &str, caps_lock: bool) -> bool {
    let Some(first) = token.chars().next() else {
        return true;
    };
    let has_lower = token.chars().any(char::is_lowercase);
    let inner_upper = token.chars().skip(1).any(char::is_uppercase);
    let all_upper = token.chars().filter(|c| c.is_alphabetic()).count() >= 2 && !has_lower;
    token.contains([
        '_', '/', '\\', '.', ':', '~', '@', '=', '#', '$', '%', '&', '<', '>', '`', '|', '{', '}',
        '[', ']', '(', ')',
    ]) || token.chars().any(|c| c.is_ascii_digit())
        || (inner_upper && has_lower)
        || (all_upper && !caps_lock)
        || first == '-'
        || token.contains("--")
}

/// Letters (incl. combining marks) plus inner apostrophes/hyphens: a token
/// that a dictionary could contain.
pub fn is_wordlike(token: &str) -> bool {
    !token.is_empty()
        && token
            .chars()
            .all(|c| c.is_alphabetic() || c == '\'' || c == '’' || c == '-' || is_mark(c))
        && token.chars().next().is_some_and(char::is_alphabetic)
}

fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}
