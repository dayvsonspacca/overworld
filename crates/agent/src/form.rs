//! Turns the form of an elicitation into questions, and the answers into its content.

use std::collections::BTreeMap;

use agent_client_protocol::v1::schema::{
    ElicitationContentValue as Value, ElicitationPropertySchema as Property, ElicitationSchema,
    EnumOption, MultiSelectItems, StringPropertySchema,
};
use anyhow::{Result, bail};
use overworld_core::model::{Question, QuestionId, QuestionOption};

const CUSTOM_SUFFIX: &str = "_custom";
/// What the adapter says when the questions are in the fields.
const GENERIC_MESSAGE: &str = "Please answer the following questions.";
/// How the adapter names the fields of `AskUserQuestion`.
const ASK_USER_PREFIX: &str = "question_";

/// One question of the form.
#[derive(Clone, Debug)]
pub(crate) struct Field {
    key: String,
    /// The field beside this one that takes an answer outside the options.
    custom: Option<String>,
    text: String,
    options: Vec<QuestionOption>,
    kind: Kind,
    required: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Text,
    Integer,
    Number,
    Boolean,
    One,
    Many,
}

/// The questions of a form, or `None` when it requires a field we cannot ask for.
pub(crate) fn fields(message: &str, schema: &ElicitationSchema) -> Option<Vec<Field>> {
    let required = |key: &String| {
        schema
            .required
            .as_ref()
            .is_some_and(|keys| keys.contains(key))
    };
    let selects = |key: &str| {
        schema
            .properties
            .get(key)
            .and_then(read_property)
            .is_some_and(|(kind, ..)| matches!(kind, Kind::One | Kind::Many))
    };

    let mut fields = Vec::new();
    for (key, property) in &schema.properties {
        if key.strip_suffix(CUSTOM_SUFFIX).is_some_and(selects) {
            continue;
        }
        let Some((kind, label, options)) = read_property(property) else {
            if required(key) {
                return None;
            }
            continue;
        };
        let custom = format!("{key}{CUSTOM_SUFFIX}");
        let custom = matches!(schema.properties.get(&custom), Some(Property::String(_)))
            .then_some(custom)
            .filter(|_| matches!(kind, Kind::One | Kind::Many));
        fields.push(Field {
            key: key.clone(),
            custom,
            text: label.unwrap_or_else(|| key.clone()),
            options,
            kind,
            required: required(key),
        });
    }

    let message = message.trim();
    if !message.is_empty() && message != GENERIC_MESSAGE {
        match fields.as_mut_slice() {
            // Its label is only a header for the message.
            [only] if only.key.starts_with(ASK_USER_PREFIX) => only.text = message.into(),
            [first, ..] => first.text = format!("{message}\n\n{}", first.text),
            [] => {}
        }
    }
    Some(fields)
}

/// Kind, label and options of a field.
fn read_property(property: &Property) -> Option<(Kind, Option<String>, Vec<QuestionOption>)> {
    let label = |title: &Option<String>, description: &Option<String>| {
        description
            .clone()
            .or_else(|| title.clone())
            .filter(|label| !label.trim().is_empty())
    };
    Some(match property {
        Property::String(text) => {
            let options = string_options(text);
            let kind = if options.is_empty() {
                Kind::Text
            } else {
                Kind::One
            };
            (kind, label(&text.title, &text.description), options)
        }
        Property::Integer(number) => (
            Kind::Integer,
            label(&number.title, &number.description),
            Vec::new(),
        ),
        Property::Number(number) => (
            Kind::Number,
            label(&number.title, &number.description),
            Vec::new(),
        ),
        Property::Boolean(choice) => {
            let options = vec![plain_option("true", "Sim"), plain_option("false", "Não")];
            (
                Kind::Boolean,
                label(&choice.title, &choice.description),
                options,
            )
        }
        Property::Array(many) => {
            let options = match &many.items {
                MultiSelectItems::String(items) => items
                    .values
                    .iter()
                    .map(|value| plain_option(value, value))
                    .collect(),
                MultiSelectItems::Titled(items) => {
                    items.options.iter().map(titled_option).collect()
                }
                _ => return None,
            };
            (Kind::Many, label(&many.title, &many.description), options)
        }
        _ => return None,
    })
}

fn string_options(text: &StringPropertySchema) -> Vec<QuestionOption> {
    if let Some(options) = &text.one_of {
        return options.iter().map(titled_option).collect();
    }
    let values = text.enum_values.iter().flatten();
    values.map(|value| plain_option(value, value)).collect()
}

fn titled_option(option: &EnumOption) -> QuestionOption {
    QuestionOption {
        key: option.value.clone(),
        label: option.title.clone(),
        detail: option.description.clone(),
    }
}

fn plain_option(key: &str, label: &str) -> QuestionOption {
    QuestionOption {
        key: key.into(),
        label: label.into(),
        detail: None,
    }
}

impl Field {
    pub(crate) fn question(&self) -> Question {
        let text = if self.kind == Kind::Many {
            format!(
                "{}\n\nVocê pode escolher mais de uma opção: separe as respostas por vírgula.",
                self.text
            )
        } else {
            self.text.clone()
        };
        Question {
            id: QuestionId::new(),
            text,
            options: self.options.clone(),
            free_text: self.options.is_empty() || self.custom.is_some(),
            answer: None,
        }
    }

    /// Adds the answer to the content of the form. An empty one skips an optional field.
    pub(crate) fn fill(&self, answer: &str, content: &mut BTreeMap<String, Value>) -> Result<()> {
        let answer = answer.trim();
        if answer.is_empty() {
            if self.required {
                bail!("Esta pergunta precisa de uma resposta");
            }
            return Ok(());
        }
        let value = match self.kind {
            Kind::Text => Value::String(answer.into()),
            Kind::Integer => match answer.parse() {
                Ok(number) => Value::Integer(number),
                Err(_) => bail!("Responda com um número inteiro"),
            },
            Kind::Number => match answer.replace(',', ".").parse::<f64>() {
                Ok(number) if number.is_finite() => Value::Number(number),
                _ => bail!("Responda com um número"),
            },
            Kind::Boolean => match self.option(answer) {
                Some(key) => Value::Boolean(key == "true"),
                None => bail!("Responda com Sim ou Não"),
            },
            Kind::One => match (self.option(answer), &self.custom) {
                (Some(key), _) => Value::String(key.into()),
                (None, Some(custom)) => {
                    content.insert(custom.clone(), Value::String(answer.into()));
                    return Ok(());
                }
                (None, None) => bail!("Escolha uma das opções"),
            },
            Kind::Many => {
                let (picked, other) = self.split(answer);
                match (&self.custom, other.is_empty()) {
                    (_, true) => {}
                    (Some(custom), false) => {
                        content.insert(custom.clone(), Value::String(other.join(", ")));
                    }
                    (None, false) => bail!("Não há a opção “{}”", other.join(", ")),
                }
                if picked.is_empty() {
                    return Ok(());
                }
                Value::StringArray(picked)
            }
        };
        content.insert(self.key.clone(), value);
        Ok(())
    }

    fn option(&self, answer: &str) -> Option<&str> {
        let by_key = self.options.iter().find(|option| option.key == answer);
        by_key
            .or_else(|| {
                let answer = answer.to_lowercase();
                self.options
                    .iter()
                    .find(|option| option.label.to_lowercase() == answer)
            })
            .map(|option| option.key.as_str())
    }

    /// Splits by commas, except inside options that have one: `Redis, em memória, Postgres`.
    fn split(&self, answer: &str) -> (Vec<String>, Vec<String>) {
        let (mut picked, mut other) = (Vec::new(), Vec::new());
        let parts: Vec<&str> = answer.split(',').collect();
        let mut start = 0;
        while start < parts.len() {
            let longest = (start + 1..=parts.len()).rev().find_map(|end| {
                let key = self.option(parts[start..end].join(",").trim())?;
                Some((end, key.to_owned()))
            });
            if let Some((end, key)) = longest {
                if !picked.contains(&key) {
                    picked.push(key);
                }
                start = end;
            } else {
                let part = parts[start].trim();
                if !part.is_empty() {
                    other.push(part.to_owned());
                }
                start += 1;
            }
        }
        (picked, other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema(value: serde_json::Value) -> ElicitationSchema {
        serde_json::from_value(value).unwrap()
    }

    fn answered(field: &Field, answer: &str) -> serde_json::Value {
        let mut content = BTreeMap::new();
        field.fill(answer, &mut content).unwrap();
        serde_json::to_value(content).unwrap()
    }

    fn ask_user() -> Vec<Field> {
        let form = schema(json!({ "type": "object", "properties": {
            "question_0": { "type": "string", "title": "Cor", "description": "Qual cor?",
                "oneOf": [{ "const": "Azul", "title": "Azul", "description": "Como o mar" },
                          { "const": "Verde", "title": "Verde" }] },
            "question_0_custom": { "type": "string", "title": "Other" },
            "question_1": { "type": "array", "description": "Quais bancos?",
                "items": { "anyOf": [{ "const": "Redis, em memória", "title": "Redis, em memória" },
                                     { "const": "Postgres", "title": "Postgres" }] } },
            "question_1_custom": { "type": "string", "title": "Other" },
        }}));
        fields(GENERIC_MESSAGE, &form).unwrap()
    }

    #[test]
    fn pairs_each_question_with_its_free_text() {
        let fields = ask_user();
        assert_eq!(fields.len(), 2);

        let color = fields[0].question();
        assert_eq!(color.text, "Qual cor?");
        assert!(color.free_text);
        assert_eq!(color.options[0].detail.as_deref(), Some("Como o mar"));
        assert_eq!(
            answered(&fields[0], "Azul"),
            json!({ "question_0": "Azul" })
        );
        assert_eq!(
            answered(&fields[0], "Roxo"),
            json!({ "question_0_custom": "Roxo" })
        );
        assert_eq!(answered(&fields[0], " "), json!({}));
    }

    #[test]
    fn keeps_the_label_that_says_what_to_fill_in() {
        let text = |message: &str, key: &str| {
            let field = json!({ "type": "string", "description": "Chave do projeto" });
            let form = schema(json!({ "type": "object", "properties": { key: field } }));
            fields(message, &form).unwrap()[0].question().text
        };
        assert_eq!(text("Qual projeto?", "question_0"), "Qual projeto?");
        assert_eq!(text(GENERIC_MESSAGE, "question_0"), "Chave do projeto");
        assert_eq!(
            text("Configure o Jira", "chave"),
            "Configure o Jira\n\nChave do projeto"
        );
    }

    #[test]
    fn splits_several_answers() {
        let fields = ask_user();
        assert!(fields[1].question().text.contains("vírgula"));
        assert_eq!(
            answered(&fields[1], "Postgres, Redis, em memória, SQLite"),
            json!({ "question_1": ["Postgres", "Redis, em memória"], "question_1_custom": "SQLite" })
        );
    }

    #[test]
    fn refuses_answers_that_do_not_fit() {
        let form = schema(
            json!({ "type": "object", "required": ["idade"], "properties": {
                "ativo": { "type": "boolean" },
                "idade": { "type": "integer" },
                "tema": { "type": "string", "enum": ["claro", "escuro"] },
            }}),
        );
        let fields = fields("Seus dados", &form).unwrap();
        assert_eq!(fields[0].question().text, "Seus dados\n\nativo");
        assert_eq!(answered(&fields[0], "sim"), json!({ "ativo": true }));
        assert_eq!(answered(&fields[1], "42"), json!({ "idade": 42 }));
        assert!(!fields[2].question().free_text);

        let mut content = BTreeMap::new();
        assert!(fields[1].fill("", &mut content).is_err());
        assert!(fields[1].fill("muitos", &mut content).is_err());
        assert!(fields[2].fill("azul", &mut content).is_err());
        assert!(content.is_empty());
    }

    #[test]
    fn gives_up_only_on_required_unknown_fields() {
        let form = |required: serde_json::Value| {
            schema(
                json!({ "type": "object", "required": required, "properties": {
                    "foto": { "type": "file" }, "nome": { "type": "string" },
                }}),
            )
        };
        assert!(fields("", &form(json!(["foto"]))).is_none());
        assert_eq!(fields("", &form(json!([]))).unwrap().len(), 1);
    }
}
