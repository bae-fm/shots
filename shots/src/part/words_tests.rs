use super::*;

fn words(text: &str) -> Words<'_> {
    let mut words = Words::default();
    for word in of(text) {
        words.say(word);
    }
    words
}

#[test]
fn a_text_gives_its_words_and_a_picture_s_data_gives_none() {
    let found: Vec<&str> = of("h(Bae.MacRow, 'row row-wide')").collect();
    assert_eq!(found, ["h", "Bae", "MacRow", "row", "row-wide"]);
    assert_eq!(of("data:image/png;base64,Row").count(), 0);
}

#[test]
fn a_key_is_named_when_each_of_its_words_is_written_down() {
    let words = words("name='gear' weight='bold'");
    assert!(words.names("gear"));
    assert!(words.names("gear:bold"));
    assert!(words.names("gear 2"));
    assert!(!words.names("gear:light"));
}

/// Whether code that writes a class whole, starts one, ends one and writes a
/// word that is neither can give an element <class>.
fn styles(class: &str) -> bool {
    words("'row' 'button-' + kind, prefix + '-spinner' 'app'").styles(class)
}

#[test]
fn a_class_that_code_writes_is_styled() {
    assert!(styles("row"));
}

#[test]
fn a_class_whose_start_code_writes_is_styled() {
    assert!(styles("button-primary"));
}

#[test]
fn a_class_whose_start_and_end_code_writes_is_styled() {
    assert!(styles("app-spinner"));
}

#[test]
fn a_class_that_only_starts_with_a_written_word_is_not_styled() {
    assert!(!styles("rows"));
}

#[test]
fn a_class_that_a_written_start_is_longer_than_is_not_styled() {
    assert!(!styles("butt"));
}

#[test]
fn a_class_whose_end_alone_code_writes_is_not_styled() {
    assert!(!styles("other-spinner"));
}

#[test]
fn a_class_of_two_written_words_that_neither_starts_nor_ends_one_is_not_styled() {
    assert!(!styles("app-row"));
}
