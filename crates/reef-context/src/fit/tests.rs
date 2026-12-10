use super::*;

#[test]
fn a_token_is_four_bytes_of_ascii_or_one_other_character() {
    assert_eq!(tokens(""), 0);
    assert_eq!(tokens("abcd"), 1);
    assert_eq!(tokens("abcde"), 2);
    assert_eq!(tokens("日本"), 2);
    assert_eq!(tokens("Größe"), 3, "four bytes of ASCII and one ö");
}

#[test]
fn a_character_is_counted_once_whatever_its_bytes() {
    assert_eq!(chars(""), 0);
    assert_eq!(chars("Größe"), 5);
    assert_eq!(chars("日本"), 2);
}
