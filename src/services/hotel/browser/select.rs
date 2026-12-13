use super::super::{HotelError, Result};

pub(super) struct Select {
    pub table: String,
    pub columns: Vec<String>,
    pub filters: Vec<Filter>,
    pub order: Option<(String, bool)>,
    pub limit: u32,
}

pub(super) struct Filter {
    pub column: String,
    pub operator: &'static str,
    pub value: Option<String>,
}

pub(super) fn parse(sql: &str) -> Result<Select> {
    if sql.len() > 4096 {
        return Err(invalid("Keep the query within 4096 bytes."));
    }
    let mut input = Input(sql.trim_ascii());
    if !input.take("SELECT") {
        return Err(invalid("Only SELECT queries are allowed."));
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
        Some((column, descending))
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
    Ok(Select {
        table,
        columns,
        filters,
        order,
        limit,
    })
}

struct Input<'a>(&'a str);

impl<'a> Input<'a> {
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
        let (number, rest) = self
            .0
            .split_once(|c: char| c.is_ascii_whitespace())
            .unwrap_or((self.0, ""));
        let unsigned = number.strip_prefix('-').unwrap_or(number);
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if digits(unsigned) || unsigned.split_once('.').is_some_and(|(a, b)| digits(a) && digits(b)) {
            self.0 = rest.trim_ascii_start();
            return Ok(number);
        }
        Err(invalid("Use a number or put text in single quotes."))
    }
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn invalid(message: &str) -> HotelError {
    HotelError::Content(message.into())
}
