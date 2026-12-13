use std::collections::BTreeMap;

use super::{Browser, HotelError, MySql, QueryBuilder, Result, Table, unavailable};

pub struct Change<'a> {
    pub table: &'a str,
    pub column: &'a str,
    pub keys: &'a str,
    pub original: &'a str,
    pub value: &'a str,
    pub confirmation: &'a str,
}

pub struct PendingEdit {
    pub target: String,
    pub(super) tx: sqlx::Transaction<'static, MySql>,
}

impl PendingEdit {
    pub async fn commit(self) -> Result<()> {
        self.tx.commit().await?;
        Ok(())
    }
}

impl Browser {
    pub async fn prepare_edit(&self, change: Change<'_>) -> Result<PendingEdit> {
        let Change {
            table,
            column,
            keys,
            original,
            value,
            confirmation,
        } = change;
        super::rows::validate_edit(table, column, value)?;
        if confirmation != format!("{table}.{column}")
            || !plain_text(value)
            || value == original
            || original.ends_with('…')
            || original.chars().count() > 512
        {
            return Err(HotelError::Content(
                "Confirm one changed, nonempty plain text value of up to 512 characters.".into(),
            ));
        }
        let keys: BTreeMap<String, String> = serde_json::from_str(keys).map_err(|_| unavailable())?;
        let mut tx = self.connection()?.begin().await?;
        let schema = Table::load(&mut tx, table).await?;
        let field = schema.column(column)?;
        if !schema.full_key
            || !field.editable
            || keys.len() != schema.keys().count()
            || value.chars().count() as i64 > field.max_chars.unwrap_or(0)
        {
            return Err(unavailable());
        }
        let mut ids = Vec::new();
        for key in schema.keys() {
            let id = keys.get(&key.name).ok_or_else(unavailable)?;
            let number = id.parse::<u64>().map_err(|_| unavailable())?;
            if number.to_string() != *id {
                return Err(unavailable());
            }
            ids.push((&key.name, number));
        }
        let identify = |query: &mut QueryBuilder<MySql>| {
            for (name, id) in &ids {
                query.push(format!("`{name}`=")).push_bind(*id).push(" AND ");
            }
        };
        let mut query = QueryBuilder::<MySql>::new(format!("UPDATE `{}` SET `{}`=", schema.name, field.name));
        query.push_bind(value).push(" WHERE ");
        identify(&mut query);
        match schema.name.as_str() {
            "users" => {
                query.push("`online`='0' AND ");
            }
            "rooms" => {
                query.push("`users_now`=0 AND ");
            }
            _ => {}
        }
        query
            .push(format!("BINARY `{}`=BINARY ", field.name))
            .push_bind(original)
            .push(" LIMIT 1");
        if query.build().persistent(false).execute(&mut *tx).await?.rows_affected() != 1 {
            return Err(HotelError::Conflict);
        }

        let mut verify = QueryBuilder::<MySql>::new(format!("SELECT COUNT(*) FROM `{}` WHERE ", schema.name));
        identify(&mut verify);
        verify.push(format!("BINARY `{}`=BINARY ", field.name)).push_bind(value);
        let matches = verify
            .build_query_scalar::<i64>()
            .persistent(false)
            .fetch_one(&mut *tx)
            .await?;
        if matches != 1 {
            return Err(HotelError::Conflict);
        }
        let row = ids
            .iter()
            .map(|(key, id)| format!("{key}={id}"))
            .collect::<Vec<_>>()
            .join(", ");
        Ok(PendingEdit {
            target: format!("{}.{} ({row})", schema.name, field.name),
            tx,
        })
    }
}

pub(super) fn plain_text(value: &str) -> bool {
    !value.is_empty()
        && value.trim() == value
        && value.chars().count() <= 512
        && !value.contains(['<', '>'])
        && !value.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
        })
}
