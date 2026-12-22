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

#[test]
fn a_class_is_styled_when_code_writes_it_or_puts_it_together() {
    let words = words("'row' 'button-' + kind, prefix + '-spinner' 'app'");
    for class in ["row", "button-primary", "app-spinner"] {
        assert!(words.styles(class), "{class}");
    }
    for class in ["rows", "butt", "other-spinner", "app-row"] {
        assert!(!words.styles(class), "{class}");
    }
}
