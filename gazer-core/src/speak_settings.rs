//! Speak and Language Control fields inside the desktop settings document.
//!
//! The Qt app still writes the rest of `settings.json`. These helpers read and
//! patch only the keys the Speak page uses, with the same defaults and the
//! same normalization as `AppSettings`. Missing keys keep the values already
//! in memory. A value of the wrong JSON type does too, matching `QJsonValue`
//! `toBool` / `toString`.

use serde_json::{Map, Value};

use crate::{
    canonical_harper_dialect, normalize_harper_dictionary, normalize_harper_replacements,
    HarperLintFilter, HarperReplacement,
};

/// Predictions, grammar checker, dialect, dictionary, and abbreviations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeakSettings {
    pub compose_predictions: bool,
    pub harper_enabled: bool,
    pub dialect: String,
    pub spelling: bool,
    pub grammar: bool,
    pub capitalization: bool,
    pub punctuation: bool,
    pub style: bool,
    pub dictionary: Vec<String>,
    pub replacements: Vec<HarperReplacement>,
}

impl Default for SpeakSettings {
    fn default() -> Self {
        Self {
            compose_predictions: true,
            harper_enabled: true,
            dialect: "American".to_owned(),
            spelling: true,
            grammar: true,
            capitalization: true,
            punctuation: true,
            style: false,
            dictionary: Vec::new(),
            replacements: Vec::new(),
        }
    }
}

impl SpeakSettings {
    fn normalized(mut self) -> Self {
        self.dialect = canonical_harper_dialect(&self.dialect).to_owned();
        self.dictionary = normalize_harper_dictionary(&self.dictionary);
        self.replacements = normalize_harper_replacements(&self.replacements);
        self
    }

    /// Category switches in the shape [`crate::harper_group_enabled`] already takes.
    #[must_use]
    pub fn lint_filter(&self) -> HarperLintFilter {
        HarperLintFilter {
            spelling: self.spelling,
            grammar: self.grammar,
            capitalization: self.capitalization,
            punctuation: self.punctuation,
            style: self.style,
        }
    }
}

/// Read the Speak keys from a settings document onto `current`.
///
/// Invalid JSON leaves `current` unchanged apart from normalization.
#[must_use]
pub fn apply_speak_settings(current: &SpeakSettings, document: &str) -> SpeakSettings {
    match serde_json::from_str::<Value>(document) {
        Ok(Value::Object(object)) => read_speak_keys(current, &object).normalized(),
        _ => current.clone().normalized(),
    }
}

/// Speak keys from a document, starting from the factory defaults.
///
/// The error is the same text Qt uses when the root is not an object, or the
/// serde message when the text is not JSON.
pub fn speak_settings_from_json(document: &str) -> Result<SpeakSettings, String> {
    let value: Value = serde_json::from_str(document).map_err(|err| err.to_string())?;
    let Value::Object(object) = value else {
        return Err("Settings JSON root must be an object".to_owned());
    };
    Ok(read_speak_keys(&SpeakSettings::default(), &object).normalized())
}

fn read_speak_keys(current: &SpeakSettings, object: &Map<String, Value>) -> SpeakSettings {
    let mut next = current.clone();
    next.compose_predictions =
        json_bool(object.get("composePredictions"), next.compose_predictions);
    next.harper_enabled = json_bool(object.get("harperEnabled"), next.harper_enabled);
    next.dialect = json_string(object.get("harperDialect"), &next.dialect);
    next.spelling = json_bool(object.get("harperSpelling"), next.spelling);
    next.grammar = json_bool(object.get("harperGrammar"), next.grammar);
    next.capitalization = json_bool(object.get("harperCapitalization"), next.capitalization);
    next.punctuation = json_bool(object.get("harperPunctuation"), next.punctuation);
    next.style = json_bool(object.get("harperStyle"), next.style);
    if object.contains_key("harperDictionary") {
        next.dictionary = json_strings(object.get("harperDictionary"));
    }
    if object.contains_key("harperReplacements") {
        next.replacements = json_replacements(object.get("harperReplacements"));
    }
    next
}

/// Write the Speak keys into `document` and leave every other key in place.
pub fn patch_speak_settings(document: &str, settings: &SpeakSettings) -> Result<String, String> {
    let mut value: Value = serde_json::from_str(document).map_err(|err| err.to_string())?;
    let Some(object) = value.as_object_mut() else {
        return Err("Settings JSON root must be an object".to_owned());
    };
    write_speak_keys(object, &settings.clone().normalized());
    serde_json::to_string_pretty(&value).map_err(|err| err.to_string())
}

fn write_speak_keys(object: &mut Map<String, Value>, settings: &SpeakSettings) {
    object.insert(
        "composePredictions".to_owned(),
        Value::Bool(settings.compose_predictions),
    );
    object.insert(
        "harperEnabled".to_owned(),
        Value::Bool(settings.harper_enabled),
    );
    object.insert(
        "harperDialect".to_owned(),
        Value::String(settings.dialect.clone()),
    );
    object.insert("harperSpelling".to_owned(), Value::Bool(settings.spelling));
    object.insert("harperGrammar".to_owned(), Value::Bool(settings.grammar));
    object.insert(
        "harperCapitalization".to_owned(),
        Value::Bool(settings.capitalization),
    );
    object.insert(
        "harperPunctuation".to_owned(),
        Value::Bool(settings.punctuation),
    );
    object.insert("harperStyle".to_owned(), Value::Bool(settings.style));
    object.insert(
        "harperDictionary".to_owned(),
        Value::Array(
            settings
                .dictionary
                .iter()
                .cloned()
                .map(Value::String)
                .collect(),
        ),
    );
    object.insert(
        "harperReplacements".to_owned(),
        Value::Array(
            settings
                .replacements
                .iter()
                .map(|rule| {
                    let mut one = Map::new();
                    one.insert("from".to_owned(), Value::String(rule.from.clone()));
                    one.insert("to".to_owned(), Value::String(rule.to.clone()));
                    Value::Object(one)
                })
                .collect(),
        ),
    );
}

fn json_bool(value: Option<&Value>, current: bool) -> bool {
    match value {
        Some(Value::Bool(bit)) => *bit,
        _ => current,
    }
}

fn json_string(value: Option<&Value>, current: &str) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        _ => current.to_owned(),
    }
}

fn json_strings(value: Option<&Value>) -> Vec<String> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect()
}

fn json_replacements(value: Option<&Value>) -> Vec<HarperReplacement> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let object = item.as_object()?;
            Some(HarperReplacement {
                from: object
                    .get("from")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                to: object
                    .get("to")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        apply_speak_settings, patch_speak_settings, speak_settings_from_json, SpeakSettings,
    };
    use crate::HarperReplacement;
    use serde_json::Value;

    #[test]
    fn missing_keys_keep_the_current_values() {
        let current = SpeakSettings {
            dictionary: vec!["kept".to_owned()],
            dialect: "British".to_owned(),
            ..SpeakSettings::default()
        };
        let next = apply_speak_settings(&current, r#"{"dwellSequence":[1200]}"#);
        assert_eq!(next.dictionary, ["kept"]);
        assert_eq!(next.dialect, "British");
        assert!(next.compose_predictions);
    }

    #[test]
    fn a_wrong_type_keeps_the_current_bool_and_a_bad_dialect_is_american() {
        let next = apply_speak_settings(
            &SpeakSettings::default(),
            r#"{"composePredictions":1,"harperDialect":"nope","harperEnabled":false}"#,
        );
        assert!(next.compose_predictions);
        assert!(!next.harper_enabled);
        assert_eq!(next.dialect, "American");
        let kept = apply_speak_settings(
            &SpeakSettings {
                dialect: "British".to_owned(),
                ..SpeakSettings::default()
            },
            r#"{"harperDialect":1}"#,
        );
        assert_eq!(kept.dialect, "British");
    }

    #[test]
    fn dictionary_and_abbreviations_are_normalized() {
        let next = speak_settings_from_json(
            r#"{"harperDictionary":["Hello","hello","not a word!",1],"harperReplacements":[{"from":" brb ","to":" be right back "},{"from":"","to":"x"}]}"#,
        )
        .expect("object");
        assert_eq!(next.dictionary, ["hello"]);
        assert_eq!(
            next.replacements,
            vec![HarperReplacement {
                from: "brb".to_owned(),
                to: "be right back".to_owned(),
            }]
        );
    }

    #[test]
    fn an_empty_array_clears_and_a_missing_array_does_not() {
        let current = SpeakSettings {
            dictionary: vec!["kept".to_owned()],
            ..SpeakSettings::default()
        };
        let cleared = apply_speak_settings(&current, r#"{"harperDictionary":[]}"#);
        assert!(cleared.dictionary.is_empty());
        let kept = apply_speak_settings(&current, "{}");
        assert_eq!(kept.dictionary, ["kept"]);
    }

    #[test]
    fn a_patch_updates_speak_keys_and_leaves_the_rest() {
        let settings = SpeakSettings {
            compose_predictions: false,
            dialect: "British".to_owned(),
            replacements: vec![HarperReplacement {
                from: "brb".to_owned(),
                to: "be right back".to_owned(),
            }],
            ..SpeakSettings::default()
        };
        let patched = patch_speak_settings(
            r#"{"dwellSequence":[1200],"composePredictions":true}"#,
            &settings,
        )
        .expect("patch");
        let value: Value = serde_json::from_str(&patched).expect("json");
        assert_eq!(value["dwellSequence"][0], 1200);
        assert_eq!(value["composePredictions"], false);
        assert_eq!(value["harperDialect"], "British");
        assert_eq!(value["harperReplacements"][0]["from"], "brb");
        assert_eq!(value["harperReplacements"][0]["to"], "be right back");
    }

    #[test]
    fn a_list_is_not_a_settings_object() {
        let err = speak_settings_from_json("[]").expect_err("array");
        assert_eq!(err, "Settings JSON root must be an object");
    }
}
