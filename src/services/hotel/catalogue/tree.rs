use std::collections::HashSet;

use super::{Hotel, HotelError, Result, lock_page, missing_page};

#[laravel::input]
#[validate(authenticated)]
pub struct MovePage {
    page_id: i32,
    previous_parent_id: Option<i32>,
    previous_position: i32,
    parent_id: Option<i32>,
    before_id: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SortPages {
    page_id: i32,
}

#[derive(sqlx::FromRow)]
struct Branch {
    id: i32,
    parent_id: Option<i32>,
    position: i32,
}

fn stale() -> HotelError {
    HotelError::Content("The catalogue order changed. Refresh the page and try again.".into())
}

pub(super) fn insert_positions(target: &[(i32, i32)], moved: &[i32], before: Option<i32>) -> Result<Vec<(i32, i32)>> {
    let index = match before {
        Some(id) => target.iter().position(|(key, _)| *key == id).ok_or_else(stale)?,
        None => target.len(),
    };
    let (left, right) = target.split_at(index);
    let next = |pos: i32| {
        pos.checked_add(1)
            .ok_or_else(|| HotelError::Content("The position limit has been reached.".into()))
    };
    let mut position = match left.last() {
        Some((_, last)) => next(*last)?,
        None => 0,
    };
    let mut updates = Vec::with_capacity(moved.len());
    for id in moved {
        updates.push((*id, position));
        position = next(position)?;
    }
    for (id, old) in right {
        if *old >= position {
            break;
        }
        updates.push((*id, position));
        position = next(position)?;
    }
    Ok(updates)
}

impl Hotel {
    pub async fn sort_pages(&self, input: &SortPages) -> Result<String> {
        let mut tx = self.pool()?.begin().await?;
        lock_page(&mut tx, input.page_id).await?;
        let children = sqlx::query_as::<_, (i32, i32)>(
            "SELECT id,position FROM catalog_pages WHERE parent_id=? AND catalog_mode='NORMAL'
             ORDER BY caption,id FOR UPDATE",
        )
        .bind(input.page_id)
        .fetch_all(&mut *tx)
        .await?;
        for (index, (id, position)) in children.iter().enumerate() {
            let next = i32::try_from(index).map_err(|_| HotelError::Conflict)?;
            if *position == next {
                continue;
            }
            sqlx::query("UPDATE catalog_pages SET position=? WHERE id=? AND parent_id=? AND catalog_mode='NORMAL'")
                .bind(next)
                .bind(id)
                .bind(input.page_id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(format!("page {}, {} children", input.page_id, children.len()))
    }

    pub async fn move_page(&self, input: &MovePage) -> Result<String> {
        let mut tx = self.pool()?.begin().await?;
        let tree = sqlx::query_as::<_, Branch>(
            "SELECT id, parent_id, position FROM catalog_pages
             WHERE catalog_mode='NORMAL' ORDER BY position, id FOR UPDATE",
        )
        .fetch_all(&mut *tx)
        .await?;
        let page = |id| tree.iter().find(|p| p.id == id).ok_or_else(missing_page);
        let source = page(input.page_id)?;
        if source.position != input.previous_position || source.parent_id != input.previous_parent_id {
            return Err(stale());
        }
        let mut seen = HashSet::from([source.id]);
        let mut parent = input.parent_id;
        while let Some(id) = parent {
            if !seen.insert(id) {
                return Err(HotelError::Content(
                    "A page cannot move inside itself or one of its children.".into(),
                ));
            }
            parent = page(id)?.parent_id;
        }
        let siblings: Vec<_> = tree
            .iter()
            .filter(|p| p.id != source.id && p.parent_id == input.parent_id)
            .map(|p| (p.id, p.position))
            .collect();
        for (id, position) in insert_positions(&siblings, &[source.id], input.before_id)? {
            sqlx::query("UPDATE catalog_pages SET parent_id=?,position=? WHERE id=? AND catalog_mode='NORMAL'")
                .bind(input.parent_id)
                .bind(position)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        let target = input.parent_id.map_or_else(|| "root".to_owned(), |id| id.to_string());
        Ok(format!("page {} to {target}", source.id))
    }

    pub async fn delete_page(&self, id: i32) -> Result<String> {
        let mut tx = self.pool()?.begin().await?;
        lock_page(&mut tx, id).await?;
        let in_use: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM catalog_pages WHERE parent_id=?)
                 OR EXISTS(SELECT 1 FROM catalog_page_offers WHERE page_id=?)
                 OR EXISTS(SELECT 1 FROM catalog_page_images WHERE page_id=?)
                 OR EXISTS(SELECT 1 FROM catalog_page_texts WHERE page_id=?)",
        )
        .bind(id)
        .bind(id)
        .bind(id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if in_use {
            return Err(HotelError::Content(
                "Only empty pages without children, offers, images or text can be deleted.".into(),
            ));
        }
        let deleted = sqlx::query("DELETE FROM catalog_pages WHERE id=? AND catalog_mode='NORMAL'")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() != 1 {
            return Err(HotelError::Conflict);
        }
        tx.commit().await?;
        Ok(id.to_string())
    }
}
