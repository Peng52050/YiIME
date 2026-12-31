use super::should_insert_on_abort;

#[test]
fn abort_fallback_emits_printable_letters_and_skips_command_keys() {
    assert_eq!(should_insert_on_abort(Some('a'), false), Some('a'));
    assert_eq!(should_insert_on_abort(Some('j'), false), Some('j'));
    assert_eq!(should_insert_on_abort(Some('a'), true), None);
    assert_eq!(should_insert_on_abort(Some('\x08'), false), None);
    assert_eq!(should_insert_on_abort(None, false), None);
}
