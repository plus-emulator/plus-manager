use std::collections::BTreeMap;

use serde::Serialize;

use super::schema::VALUE_CHARS;
use super::{HotelError, Result, Table, rows};

type Values = BTreeMap<String, Option<String>>;

#[derive(Serialize)]
#[serde(tag = "kind", content = "values", rename_all = "lowercase")]
pub enum Preview {
    Create(Values),
    Edit(Values),
    Delete,
}

#[derive(Serialize)]
pub struct Order {
    pub(super) column: String,
    pub(super) descending: bool,
}

pub struct Query {
    pub preview: Option<Preview>,
    pub(super) table: String,
    pub(super) columns: Vec<String>,
    pub(super) filters: Vec<Filter>,
    pub(super) order: Option<Order>,
    pub(super) limit: u32,
    pub(super) whole_key: bool,
}

pub(super) struct Filter {
    pub column: String,
    pub operator: &'static str,
    pub value: Option<String>,
}

pub fn parse(sql: &str) -> Result<Query> {
    if sql.len() > 4096 {
        return Err(invalid("Keep the query within 4096 bytes."));
    }
    let sql = sql.trim_ascii();
    let mut input = Input(sql.strip_suffix(';').unwrap_or(sql).trim_ascii_end());
    if !input.take("SELECT") {
        return input.write();
    }
    let mut columns = Vec::new();
    if !input.take("*") {
        loop {
            if columns.len() == 64 {
                return Err(invalid("Select up to 64 columns."));
            }
            columns.push(input.name()?);
            if !input.take(",") {
                break;
            }
        }
    }
    if !input.take("FROM") {
        return Err(invalid("Use FROM followed by one table name."));
    }
    let table = input.name()?;

    let mut filters = Vec::new();
    if input.take("WHERE") {
        loop {
            if filters.len() == 8 {
                return Err(invalid("Use up to 8 filters joined by AND."));
            }
            filters.push(input.filter()?);
            if !input.take("AND") {
                break;
            }
        }
    }

    let order = if input.take("ORDER") {
        if !input.take("BY") {
            return Err(invalid("Use ORDER BY followed by one column name."));
        }
        let column = input.name()?;
        let descending = input.take("DESC");
        if !descending {
            input.take("ASC");
        }
        Some(Order { column, descending })
    } else {
        None
    };
    let limit = if input.take("LIMIT") {
        input
            .number()?
            .parse::<u32>()
            .ok()
            .filter(|limit| (1..=50).contains(limit))
            .ok_or_else(|| invalid("Use a LIMIT between 1 and 50."))?
    } else {
        50
    };
    if !input.0.is_empty() {
        return Err(invalid(
            "Use one SELECT with optional WHERE, ORDER BY and LIMIT clauses.",
        ));
    }
    Ok(Query {
        preview: None,
        table,
        columns,
        filters,
        order,
        limit,
        whole_key: false,
    })
}

struct Input<'a>(&'a str);

impl<'a> Input<'a> {
    fn write(&mut self) -> Result<Query> {
        let (table, preview) = if self.take("INSERT") {
            self.require("INTO")?;
            let table = self.name()?;
            self.require("(")?;
            let mut names = vec![self.name()?];
            while self.take(",") {
                names.push(self.name()?);
            }
            self.require(")")?;
            self.require("VALUES")?;
            self.require("(")?;
            let mut values = Values::new();
            for name in names {
                if !values.is_empty() {
                    self.require(",")?;
                }
                Self::assign(&mut values, name, Some(self.value()?))?;
            }
            self.require(")")?;
            (table, Preview::Create(values))
        } else if self.take("UPDATE") {
            let table = self.name()?;
            self.require("SET")?;
            let mut values = Values::new();
            loop {
                let name = self.name()?;
                self.require("=")?;
                let value = if self.take("NULL") { None } else { Some(self.value()?) };
                Self::assign(&mut values, name, value)?;
                if !self.take(",") {
                    break;
                }
            }
            (table, Preview::Edit(values))
        } else if self.take("DELETE") {
            self.require("FROM")?;
            (self.name()?, Preview::Delete)
        } else {
            return Err(invalid("Use one SELECT, INSERT, UPDATE or DELETE statement."));
        };
        let mut filters = Vec::new();
        if !matches!(preview, Preview::Create(_)) {
            self.require("WHERE")?;
            loop {
                let column = self.name()?;
                self.require("=")?;
                filters.push(Filter {
                    column,
                    operator: "=",
                    value: Some(self.value()?),
                });
                if !self.take("AND") {
                    break;
                }
            }
        }
        if !self.0.is_empty() {
            return Err(invalid(
                "Use one statement for one row. Include only primary key comparisons after WHERE.",
            ));
        }
        Ok(Query {
            whole_key: !matches!(preview, Preview::Create(_)),
            table,
            preview: Some(preview),
            columns: vec![],
            filters,
            order: None,
            limit: 1,
        })
    }

    fn assign(values: &mut Values, name: String, value: Option<String>) -> Result<()> {
        if values.insert(name, value).is_some() || values.len() > 64 {
            return Err(invalid("Choose up to 64 fields and specify each one once."));
        }
        Ok(())
    }

    fn require(&mut self, token: &str) -> Result<()> {
        if !self.take(token) {
            return Err(HotelError::Content(format!(
                "Expected {token}. Use the full primary key for UPDATE or DELETE."
            )));
        }
        Ok(())
    }

    fn take(&mut self, token: &str) -> bool {
        let Some((head, rest)) = self.0.split_at_checked(token.len()) else {
            return false;
        };
        if !head.eq_ignore_ascii_case(token) || (token.starts_with(is_name_char) && rest.starts_with(is_name_char)) {
            return false;
        }
        self.0 = rest.trim_ascii_start();
        true
    }

    fn name(&mut self) -> Result<String> {
        let (name, rest) = if let Some(quoted) = self.0.strip_prefix('`') {
            quoted
                .split_once('`')
                .ok_or_else(|| invalid("Close the name with a backtick."))?
        } else {
            self.0
                .split_at(self.0.find(|c| !is_name_char(c)).unwrap_or(self.0.len()))
        };
        if name.is_empty() || !name.chars().all(is_name_char) {
            return Err(invalid(
                "Use only A-Z, a-z, digits and underscores in table and column names.",
            ));
        }
        self.0 = rest.trim_ascii_start();
        Ok(name.to_owned())
    }

    fn filter(&mut self) -> Result<Filter> {
        let column = self.name()?;
        let (operator, value) = if self.take("IS") {
            let operator = if self.take("NOT") { "IS NOT NULL" } else { "IS NULL" };
            if !self.take("NULL") {
                return Err(invalid("Use IS NULL or IS NOT NULL."));
            }
            (operator, None)
        } else {
            let operator = ["=", "!=", "<=", ">=", "<", ">", "LIKE"]
                .into_iter()
                .find(|operator| self.take(operator))
                .ok_or_else(|| invalid("Use =, !=, <, >, <=, >=, LIKE, IS NULL or IS NOT NULL."))?;
            (operator, Some(self.value()?))
        };
        Ok(Filter {
            column,
            operator,
            value,
        })
    }

    fn value(&mut self) -> Result<String> {
        if let Some(mut text) = self.0.strip_prefix('\'') {
            let mut value = String::new();
            while let Some((part, rest)) = text.split_once('\'') {
                value.push_str(part);
                let Some(next) = rest.strip_prefix('\'') else {
                    self.0 = rest.trim_ascii_start();
                    return Ok(value);
                };
                value.push('\'');
                text = next;
            }
            return Err(invalid("Close the text with a single quote."));
        }
        Ok(self.number()?.to_owned())
    }

    fn number(&mut self) -> Result<&'a str> {
        let end = self
            .0
            .find(|c: char| c.is_ascii_whitespace() || c == ',' || c == ')')
            .unwrap_or(self.0.len());
        let (number, rest) = self.0.split_at(end);
        let unsigned = number.strip_prefix('-').unwrap_or(number);
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if digits(unsigned) || unsigned.split_once('.').is_some_and(|(a, b)| digits(a) && digits(b)) {
            self.0 = rest.trim_ascii_start();
            return Ok(number);
        }
        Err(invalid("Use a number or put text in single quotes."))
    }
}

impl Query {
    pub(super) fn row(table: &str, keys: BTreeMap<String, String>) -> Self {
        let filters = keys
            .into_iter()
            .map(|(column, value)| Filter {
                column,
                operator: "=",
                value: Some(value),
            })
            .collect();
        Self {
            preview: None,
            table: table.to_owned(),
            columns: vec![],
            filters,
            order: None,
            limit: 1,
            whole_key: true,
        }
    }

    pub fn sorted_by(mut self, column: String, descending: bool) -> Self {
        if self.preview.is_none() && !self.whole_key {
            self.order = Some(Order { column, descending });
        }
        self
    }

    pub(super) fn validate_target(&self, table: &Table) -> Result<()> {
        if let Some(Preview::Create(values)) = &self.preview {
            return rows::validate_insert(&table.create_fields(), values);
        }
        if !self.whole_key {
            return Ok(());
        }
        if !table.full_key
            || table.keys().count() != self.filters.len()
            || !table.keys().all(|key| {
                self.filters
                    .iter()
                    .any(|filter| filter.column == key.name && filter.operator == "=" && filter.value.is_some())
            })
        {
            return Err(HotelError::Content(format!(
                "Use WHERE with one exact value for each primary key. {}",
                table.key_hint()
            )));
        }
        if matches!(self.preview, Some(Preview::Delete)) && !table.row_actions {
            return Err(invalid(
                "Deletion is unavailable for this table. Check Row actions for supported tables.",
            ));
        }
        Ok(())
    }

    pub(super) fn validate_row(&self, table: &Table, rows: &[Vec<Option<String>>]) -> Result<()> {
        if !self.whole_key {
            return Ok(());
        }
        let [row] = rows else {
            return Err(invalid("No single row matches this key."));
        };
        for key in &self.filters {
            if !table
                .columns
                .iter()
                .zip(row)
                .any(|(c, value)| c.name == key.column && value == &key.value)
            {
                return Err(invalid("The row key must match exactly."));
            }
        }
        let complete = |v: &Option<String>| v.as_ref().is_none_or(|s| s.chars().count() <= VALUE_CHARS);
        match &self.preview {
            Some(Preview::Edit(values)) => {
                for (name, value) in values {
                    let Some((field, original)) = table.columns.iter().zip(row).find(|(c, _)| c.name == *name) else {
                        return Err(super::unavailable());
                    };
                    if !field.editable || !complete(original) || (!field.schema.allow_null && value.is_none()) {
                        return Err(invalid(
                            "Choose editable fields with complete values. Check Structure for column access.",
                        ));
                    }
                    if let Some(value) = value {
                        field.schema.validate(value)?;
                        rows::validate_edit(&table.name, name, value)?;
                    }
                }
            }
            Some(Preview::Delete) if !row.iter().all(complete) => {
                return Err(invalid("A row with truncated values cannot be deleted."));
            }
            _ => {}
        }
        Ok(())
    }
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn invalid(message: &str) -> HotelError {
    HotelError::Content(message.into())
}
