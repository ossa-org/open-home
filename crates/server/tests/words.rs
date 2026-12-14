//! The words the interface knows are the ones of the SDK.

use std::path::Path;

use open_home_protocol::{ActionMeaning, Kind, Meaning, Tone};

const FILE: &str = "../../web/src/things/words.ts";

fn one_of<'a>(name: &str, words: impl Iterator<Item = &'a str>) -> String {
    let words: Vec<_> = words.map(|word| format!("\n  | \"{word}\"")).collect();
    format!("\nexport type {name} ={};\n", words.concat())
}

/// With `OPEN_HOME_WRITE=1` it writes the file instead of comparing it.
#[test]
fn the_interface_knows_the_words_of_the_sdk() {
    let tones: Vec<_> = Tone::ALL.iter().map(|tone| tone.as_str()).collect();
    let tones = serde_json::to_string(&tones).expect("json");
    let wanted = [
        "/* Written by crates/server/tests/words.rs from the words of the SDK. */\n".to_owned(),
        one_of("Meaning", Meaning::KNOWN.iter().map(Meaning::as_str)),
        one_of(
            "ActionMeaning",
            ActionMeaning::KNOWN.iter().map(ActionMeaning::as_str),
        ),
        one_of("Kind", Kind::KNOWN.iter().map(Kind::as_str)),
        one_of("Tone", Tone::ALL.iter().map(|tone| tone.as_str())),
        format!("\nexport const TONES: readonly Tone[] = {tones};\n"),
    ]
    .concat();
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
    if std::env::var_os("OPEN_HOME_WRITE").is_some() {
        std::fs::write(&file, &wanted).expect("written");
    }
    let found = std::fs::read_to_string(&file).expect("words.ts");
    assert_eq!(
        found, wanted,
        "run `OPEN_HOME_WRITE=1 cargo test --test words`"
    );
}
