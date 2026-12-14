use serde::{Serialize, Serializer};
use sqlx::FromRow;

use super::{Column, HotelError, Result, product, rows};

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Integer,
    Decimal,
    Enum,
    Text,
    Flag,
    Video,
    Image,
    #[default]
    Other,
}

#[derive(Clone, Serialize, FromRow)]
pub(super) struct Schema {
    sql_type: String,
    nullable: bool,
    pub(super) allow_null: bool,
    #[sqlx(skip)]
    pub(super) allow_empty: bool,
    #[sqlx(skip)]
    pub(super) product_target: Option<&'static str>,
    pub(super) max_chars: Option<i64>,
    #[sqlx(skip)]
    pub(super) kind: Kind,
    #[sqlx(skip)]
    options: Vec<String>,
    #[sqlx(skip)]
    #[serde(serialize_with = "serialize_bound")]
    pub(super) min: Option<i128>,
    #[sqlx(skip)]
    #[serde(serialize_with = "serialize_bound")]
    pub(super) max: Option<i128>,
    #[sqlx(skip)]
    pub(super) limit: Option<i64>,
}

fn serialize_bound<S: Serializer>(value: &Option<i128>, serializer: S) -> std::result::Result<S::Ok, S::Error> {
    value.map(|bound| bound.to_string()).serialize(serializer)
}

impl Column {
    pub(super) fn apply_schema(&mut self, table: &str, optional_text: bool) {
        let schema = &mut self.schema;
        let unsigned = schema.sql_type.split_ascii_whitespace().any(|part| part == "unsigned");
        schema.limit = schema.max_chars.map(|n| n.min(512));
        schema.kind = match self.data_type.as_str() {
            "date" | "datetime" | "time" | "timestamp" => {
                schema.limit = Some(26);
                Kind::Text
            }
            "decimal" | "float" | "double" => {
                schema.min = unsigned.then_some(0);
                Kind::Decimal
            }
            "char" | "varchar" | "tinytext" | "text" | "mediumtext" | "longtext" => Kind::Text,
            "enum" => {
                schema.options = enum_choices(&schema.sql_type).unwrap_or_default();
                self.editable &= !schema.options.is_empty();
                Kind::Enum
            }
            _ if self.integer
                && matches!(
                    (table, self.name.as_str()),
                    ("catalog_pages", "visible" | "enabled")
                        | ("catalog_offers", "enabled")
                        | ("furniture", "allow_trade" | "allow_gift" | "tradeable")
                ) =>
            {
                schema.min = Some(0);
                schema.max = Some(1);
                Kind::Flag
            }
            data_type if self.integer => {
                let bits = match data_type {
                    "tinyint" => 8,
                    "smallint" => 16,
                    "mediumint" => 24,
                    "int" => 32,
                    _ => 64,
                };
                let edge = 1_i128 << if unsigned { bits } else { bits - 1 };
                let mut min = if unsigned { 0 } else { -edge };
                let mut max = edge - 1;
                let name = self.name.as_str();
                if matches!((table, name), ("users", "credits") | ("user_currencies", "amount"))
                    || matches!(
                        name,
                        "price" | "cost_credits" | "cost_points" | "price_credits" | "price_points"
                    )
                {
                    min = 0;
                }
                if table == "catalog_offer_products" && name == "amount" {
                    min = 1;
                    max = max.min(1000);
                }
                schema.min = Some(min);
                schema.max = Some(max);
                Kind::Integer
            }
            _ => Kind::Other,
        };
        rows::apply_policy(table, &self.name, schema);
        if table == product::TABLE {
            schema.product_target = product::target(&self.name);
            schema.allow_null = self.editable && schema.nullable && schema.product_target.is_some();
            schema.allow_empty = self.name == "extra_param" && schema.kind == Kind::Text;
            if schema.kind == Kind::Integer && self.name != "position" {
                schema.min = Some(i128::from(self.name != "pet_type"));
            }
            return;
        }
        if table == "users" {
            schema.allow_null = self.editable && schema.nullable;
            schema.allow_empty =
                schema.kind == Kind::Text && self.data_type.ends_with("char") && self.name != "username";
            return;
        }
        schema.allow_null &= optional_text
            && schema.nullable
            && self.editable
            && schema.kind == Kind::Text
            && !self.name.ends_with("_id");
    }
}

impl Schema {
    pub(super) fn validate(&self, value: &str) -> Result<()> {
        match self.kind {
            Kind::Integer | Kind::Flag => {
                let number = value
                    .parse::<i128>()
                    .ok()
                    .filter(|n| n.to_string() == value)
                    .ok_or_else(|| HotelError::Content("Enter a whole number without leading zeros.".into()))?;
                if self.min.is_some_and(|min| number < min) || self.max.is_some_and(|max| number > max) {
                    return Err(HotelError::Content(
                        "The number is outside the allowed range for this column.".into(),
                    ));
                }
            }
            Kind::Decimal => {
                if !value
                    .parse::<f64>()
                    .is_ok_and(|n| n.is_finite() && (self.min.is_none() || n >= 0.0))
                {
                    return Err(HotelError::Content("Enter a valid number for this column.".into()));
                }
            }
            Kind::Enum if !self.options.iter().any(|choice| choice == value) => {
                return Err(HotelError::Content("Choose one of the listed values.".into()));
            }
            _ if self.limit.is_none_or(|n| value.chars().count() as i64 > n) => {
                return Err(HotelError::Content("The value is too long for this column.".into()));
            }
            _ => {}
        }
        Ok(())
    }
}

fn enum_choices(sql_type: &str) -> Option<Vec<String>> {
    let mut chars = sql_type.strip_prefix("enum(")?.strip_suffix(')')?.chars().peekable();
    let mut choices = Vec::new();
    loop {
        if chars.next()? != '\'' {
            return None;
        }
        let mut choice = String::new();
        loop {
            let ch = match chars.next()? {
                '\'' if chars.next_if_eq(&'\'').is_some() => '\'',
                '\'' => break,
                '\\' => match chars.next()? {
                    'n' => '\n',
                    'r' => '\r',
                    '0' => '\0',
                    '\\' => '\\',
                    _ => return None,
                },
                ch => ch,
            };
            choice.push(ch);
        }
        choices.push(choice);
        match chars.next() {
            Some(',') => {}
            None => return Some(choices),
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::enum_choices;

    #[test]
    fn enum_labels_preserve_order_quotes_commas_and_empty_strings() {
        let sql = r"enum('NORMAL','it''s','hello, world','','here\\local','a\nb','c\rd','e\0f','🐤')";
        assert_eq!(
            enum_choices(sql).unwrap(),
            [
                "NORMAL",
                "it's",
                "hello, world",
                "",
                "here\\local",
                "a\nb",
                "c\rd",
                "e\0f",
                "🐤"
            ]
        );
    }

    #[test]
    fn malformed_enum_metadata_never_supplies_partial_choices() {
        for sql in [
            "enum()",
            "enum('a',)",
            "enum('x','broken)",
            "enum('a')extra",
            r"enum('x','y\q')",
        ] {
            assert!(enum_choices(sql).is_none());
        }
    }
}
