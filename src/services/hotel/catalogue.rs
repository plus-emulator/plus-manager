use super::{Hotel, HotelError, Result};
use serde::Serialize;
use sqlx::FromRow;

#[derive(Serialize, FromRow)]
struct Page {
    id: i32,
    caption: String,
    position: i32,
    visible: bool,
    enabled: bool,
    parent_id: Option<i32>,
}

#[derive(Serialize, FromRow)]
struct Offer {
    id: i32,
    name: String,
    credits: u32,
    points: u32,
    points_type: u32,
    enabled: bool,
    placements: i64,
}

#[derive(Serialize)]
pub struct Catalogue {
    pages: Vec<Page>,
    selected: Option<i32>,
    offers: Vec<Offer>,
    more: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PageDetails {
    #[validate(required, max_length(128))]
    caption: String,
    parent_id: Option<i32>,
    position: i32,
    visible: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Pricing {
    #[validate(required, max_value(1000000))]
    credits: u32,
    #[validate(required, max_value(1000000))]
    points: u32,
    #[validate(required, max_value(2147483647))]
    points_type: u32,
    enabled: bool,
    #[validate(min_value(1), max_value(1000))]
    pub amount: Option<u32>,
    pub furniture_id: Option<u32>,
    pub page_id: Option<i32>,
}

fn missing_page() -> HotelError {
    HotelError::Content("Choose an existing catalogue page. Refresh the list and try again.".into())
}

impl Hotel {
    pub async fn catalogue(&self, selected: Option<i32>, offset: u32) -> Result<Catalogue> {
        let pool = self.pool()?;
        let pages = sqlx::query_as::<_, Page>(
            "SELECT id, caption, position, visible, enabled, parent_id
             FROM catalog_pages WHERE catalog_mode='NORMAL' ORDER BY caption, id",
        )
        .fetch_all(pool)
        .await?;
        let selected = selected.or_else(|| pages.first().map(|p| p.id));
        let mut offers = sqlx::query_as::<_, Offer>(
            "SELECT o.id, o.localization_key AS name, o.cost_credits AS credits,
                    o.cost_points AS points, o.points_type, o.enabled,
                    (SELECT COUNT(*) FROM catalog_page_offers a WHERE a.offer_id=o.id) AS placements
             FROM catalog_page_offers p
             JOIN catalog_offers o ON o.id=p.offer_id
             JOIN catalog_pages c ON c.id=p.page_id
             WHERE p.page_id=? AND c.catalog_mode='NORMAL'
             ORDER BY p.position, o.id LIMIT 41 OFFSET ?",
        )
        .bind(selected)
        .bind(offset)
        .fetch_all(pool)
        .await?;
        let more = offers.len() > 40;
        offers.truncate(40);
        Ok(Catalogue {
            pages,
            selected,
            offers,
            more,
        })
    }

    pub async fn create_page(&self, details: &PageDetails) -> Result<String> {
        let pool = self.pool()?;
        if let Some(id) = details.parent_id {
            sqlx::query("SELECT id FROM catalog_pages WHERE id=? AND catalog_mode='NORMAL'")
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or_else(missing_page)?;
        }
        let result = sqlx::query("INSERT INTO catalog_pages (caption,parent_id,position,visible) VALUES (?,?,?,?)")
            .bind(&details.caption)
            .bind(details.parent_id)
            .bind(details.position)
            .bind(details.visible)
            .execute(pool)
            .await?;
        Ok(result.last_insert_id().to_string())
    }

    pub async fn edit_page(&self, id: i32, details: &PageDetails) -> Result<String> {
        let result =
            sqlx::query("UPDATE catalog_pages SET caption=?,position=?,visible=? WHERE id=? AND catalog_mode='NORMAL'")
                .bind(&details.caption)
                .bind(details.position)
                .bind(details.visible)
                .bind(id)
                .execute(self.pool()?)
                .await?;
        if result.rows_affected() != 1 {
            return Err(HotelError::Conflict);
        }
        Ok(id.to_string())
    }

    pub async fn create_offer(&self, price: &Pricing, page: i32, furniture: u32) -> Result<String> {
        let mut tx = self.pool()?.begin().await?;
        sqlx::query("SELECT id FROM catalog_pages WHERE id=? AND catalog_mode='NORMAL' FOR UPDATE")
            .bind(page)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(missing_page)?;
        let key: String = sqlx::query_scalar("SELECT item_name FROM furniture WHERE id=? AND type IN ('s','i')")
            .bind(furniture)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| HotelError::Content("Choose a floor or wall item from Furniture.".into()))?;
        let offer = sqlx::query(
            "INSERT INTO catalog_offers (localization_key, cost_credits, cost_points, points_type, enabled)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(key)
        .bind(price.credits)
        .bind(price.points)
        .bind(price.points_type)
        .bind(price.enabled)
        .execute(&mut *tx)
        .await?
        .last_insert_id();
        sqlx::query(
            "INSERT INTO catalog_offer_products (offer_id, position, product_type, furniture_id, amount)
             VALUES (?, 0, 'furni', ?, ?)",
        )
        .bind(offer)
        .bind(furniture)
        .bind(price.amount.unwrap_or(1))
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO catalog_page_offers (page_id, offer_id, position)
             SELECT ?, ?, COALESCE(MAX(position), -1) + 1 FROM catalog_page_offers WHERE page_id=?",
        )
        .bind(page)
        .bind(offer)
        .bind(page)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(offer.to_string())
    }

    pub async fn edit_offer(&self, id: i32, price: &Pricing) -> Result<String> {
        let result = sqlx::query(
            "UPDATE catalog_offers o SET cost_credits=?, cost_points=?, points_type=?, enabled=?
             WHERE id=? AND EXISTS (
                 SELECT 1 FROM catalog_page_offers p JOIN catalog_pages c ON c.id=p.page_id
                 WHERE p.offer_id=o.id AND c.catalog_mode='NORMAL'
             )",
        )
        .bind(price.credits)
        .bind(price.points)
        .bind(price.points_type)
        .bind(price.enabled)
        .bind(id)
        .execute(self.pool()?)
        .await?;
        if result.rows_affected() != 1 {
            return Err(HotelError::Conflict);
        }
        Ok(id.to_string())
    }
}
