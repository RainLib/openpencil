//! Accepted characters for a focused Inspector draft.

use crate::ui_draft::PropertyFocus;
use jian_core::text_input::TextInputState;

/// Property-panel input gate. Free-text rows take any printable char;
/// hex rows cap at the focus's `#RRGGBB(AA)` width with a sticky `#`
/// prefix; everything else is numeric.
///
/// Caret byte-index is also the char index (drafts are ASCII). `-` /
/// `#` are gated on the caret being at the start, NOT on the draft
/// being empty: typing `-` at the head of an existing `40` is a valid
/// edit (`-40`).
pub fn property_focus_accepts(focus: PropertyFocus, input: &TextInputState, c: char) -> bool {
    let replacing_all = input.is_select_all();
    let draft = input.text();
    let pos = if replacing_all {
        0
    } else {
        input.caret().min(draft.len())
    };
    if focus.is_free_text() || focus == PropertyFocus::LineHeight {
        // Widget text rows (placeholder / value / label / icon names /
        // bind key) take any non-control character. Line height validates
        // the whole unit/Auto token on commit, not a filtered numeric prefix.
        !c.is_control()
    } else if focus.is_hex() {
        // Most colour rows cap at `#RRGGBB`; fill and page background
        // rows additionally author `#RRGGBBAA`. Keep that exception on
        // the focus type so adding it cannot silently widen fill /
        // stroke inputs.
        (replacing_all || draft.len() < focus.hex_max_len().unwrap_or(7))
            && (c.is_ascii_hexdigit() || (c == '#' && pos == 0 && !draft.starts_with('#')))
    } else {
        c.is_ascii_digit()
            || (matches!(
                focus,
                PropertyFocus::Scale(crate::selection_scale::ScaleField::Factor)
            ) && matches!(c, 'x' | 'X' | '×' | '%' | ' '))
            || (c == '-' && pos == 0 && (replacing_all || !draft.starts_with('-')))
            || (c == '.' && focus.accepts_decimal() && (replacing_all || !draft.contains('.')))
    }
}
