use std::collections::HashSet;

use serde::Deserialize;
use sqlx::{MySql, MySqlConnection, QueryBuilder};

use super::{Hotel, HotelError, Result, append_offer, lock_page, tree::insert_positions};

#[laravel::input]
#[validate(authenticated)]
pub struct MoveOffers {
    page_id: i32,
    target_id: i32,
    before_id: Option<i32>,
    #[validate(required, max_length(1600))]
    offer_ids: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Removal {
    page_id: i32,
    #[validate(required, max_length(1600))]
    offer_ids: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct OfferPrices {
    page_id: i32,
    #[validate(required, max_length(1600))]
    offer_ids: String,
    #[validate(required, max_value(1000000))]
    credits: u32,
    #[validate(required, max_value(1000000))]
    points: u32,
    #[validate(required, max_value(2147483647))]
    points_type: u32,
    enabled: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Bundle {
    page_id: i32,
    #[validate(required, max_length(64))]
    name: String,
    #[validate(required, max_length(2000))]
    products: String,
    #[validate(required, max_value(1000000))]
    credits: u32,
    #[validate(required, max_value(1000000))]
    points: u32,
    #[validate(required, max_value(2147483647))]
    points_type: u32,
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BundleItem {
    furniture_id: u32,
    amount: u32,
}

impl Bundle {
    fn items(&self) -> Result<Vec<BundleItem>> {
        let name = self.name.trim();
        if name.is_empty() || name.contains(['<', '>']) || name.chars().any(char::is_control) {
            return Err(HotelError::Content("Enter a plain text name for this bundle.".into()));
        }
        let invalid = || {
            HotelError::Content(
                "Choose 2 to 20 different pieces of furniture with a total quantity of up to 1,000.".into(),
            )
        };
        let items: Vec<BundleItem> = serde_json::from_str(&self.products).map_err(|_| invalid())?;
        let mut ids = HashSet::new();
        if !(2..=20).contains(&items.len())
            || items
                .iter()
                .any(|item| !(1..=1000).contains(&item.amount) || !ids.insert(item.furniture_id))
            || items.iter().map(|item| item.amount).sum::<u32>() > 1000
        {
            return Err(invalid());
        }
        Ok(items)
    }
}

async fn placements(conn: &mut MySqlConnection, page: i32) -> Result<Vec<(i32, i32)>> {
    Ok(sqlx::query_as(
        "SELECT offer_id,position FROM catalog_page_offers WHERE page_id=? ORDER BY position,offer_id FOR UPDATE",
    )
    .bind(page)
    .fetch_all(conn)
    .await?)
}

fn selection(offers: &[(i32, i32)], raw: &str) -> Result<Vec<i32>> {
    let invalid = || HotelError::Content("Choose 1 to 100 different offers on this page.".into());
    let keys: Vec<i32> = serde_json::from_str(raw).map_err(|_| invalid())?;
    if !(1..=100).contains(&keys.len()) {
        return Err(invalid());
    }
    let count = keys.len();
    let ids: HashSet<_> = keys.into_iter().collect();
    let ordered: Vec<_> = offers
        .iter()
        .filter(|(id, _)| ids.contains(id))
        .map(|(id, _)| *id)
        .collect();
    if ordered.len() != count {
        return Err(invalid());
    }
    Ok(ordered)
}

fn bind_ids(query: &mut QueryBuilder<MySql>, ids: &[i32]) {
    query.push(" IN (");
    let mut list = query.separated(",");
    for id in ids {
        list.push_bind(*id);
    }
    query.push(")");
}

impl Hotel {
    pub async fn move_offers(&self, input: &MoveOffers) -> Result<String> {
        let (source, target) = (input.page_id, input.target_id);
        let mut tx = self.pool()?.begin().await?;
        lock_page(&mut tx, source.min(target)).await?;
        if source != target {
            lock_page(&mut tx, source.max(target)).await?;
        }
        let mut current = placements(&mut tx, source).await?;
        let moved = selection(&current, &input.offer_ids)?;
        if source == target {
            current.retain(|(id, _)| !moved.contains(id));
        } else {
            current = placements(&mut tx, target).await?;
            if current.iter().any(|(id, _)| moved.contains(id)) {
                return Err(HotelError::Content(
                    "Some offers already appear on the destination page. No offers moved.".into(),
                ));
            }
        }
        let updates = insert_positions(&current, &moved, input.before_id)?;
        if source != target {
            let mut query = QueryBuilder::<MySql>::new("UPDATE catalog_page_offers SET page_id=");
            query
                .push_bind(target)
                .push(" WHERE page_id=")
                .push_bind(source)
                .push(" AND offer_id");
            bind_ids(&mut query, &moved);
            if query.build().persistent(false).execute(&mut *tx).await?.rows_affected() != moved.len() as u64 {
                return Err(HotelError::Conflict);
            }
        }
        for chunk in updates.chunks(200) {
            let mut query = QueryBuilder::<MySql>::new("UPDATE catalog_page_offers SET position=CASE offer_id");
            for (id, pos) in chunk {
                query.push(" WHEN ").push_bind(*id).push(" THEN ").push_bind(*pos);
            }
            query
                .push(" ELSE position END WHERE page_id=")
                .push_bind(target)
                .push(" AND offer_id");
            bind_ids(&mut query, &chunk.iter().map(|(id, _)| *id).collect::<Vec<_>>());
            query.build().persistent(false).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(format!("page {source} to {target}, offers {moved:?}"))
    }

    pub async fn remove_offers(&self, input: &Removal) -> Result<String> {
        let mut tx = self.pool()?.begin().await?;
        lock_page(&mut tx, input.page_id).await?;
        let selected = selection(&placements(&mut tx, input.page_id).await?, &input.offer_ids)?;
        let mut query = QueryBuilder::<MySql>::new("DELETE FROM catalog_page_offers WHERE page_id=");
        query.push_bind(input.page_id).push(" AND offer_id");
        bind_ids(&mut query, &selected);
        if query.build().persistent(false).execute(&mut *tx).await?.rows_affected() != selected.len() as u64 {
            return Err(HotelError::Conflict);
        }
        tx.commit().await?;
        Ok(format!("page {}, offers {selected:?}", input.page_id))
    }

    pub async fn update_prices(&self, input: &OfferPrices) -> Result<String> {
        let mut tx = self.pool()?.begin().await?;
        lock_page(&mut tx, input.page_id).await?;
        let selected = selection(&placements(&mut tx, input.page_id).await?, &input.offer_ids)?;
        let mut query = QueryBuilder::<MySql>::new("UPDATE catalog_offers SET cost_credits=");
        query
            .push_bind(input.credits)
            .push(", cost_points=")
            .push_bind(input.points)
            .push(", points_type=")
            .push_bind(input.points_type)
            .push(", enabled=")
            .push_bind(input.enabled)
            .push(" WHERE id");
        bind_ids(&mut query, &selected);
        query.build().persistent(false).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(format!("page {}, offers {selected:?}", input.page_id))
    }

    pub async fn create_bundle(&self, input: &Bundle) -> Result<String> {
        let items = input.items()?;
        let mut tx = self.pool()?.begin().await?;
        lock_page(&mut tx, input.page_id).await?;
        for item in &items {
            sqlx::query("SELECT id FROM furniture WHERE id=? AND type IN ('s','i') LOCK IN SHARE MODE")
                .bind(item.furniture_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| HotelError::Content("Choose existing floor or wall furniture for every item.".into()))?;
        }
        let id = sqlx::query(
            "INSERT INTO catalog_offers (localization_key,cost_credits,cost_points,points_type,enabled,bulk_purchase)
                     VALUES (?,?,?,?,?,0)",
        )
        .bind(input.name.trim())
        .bind(input.credits)
        .bind(input.points)
        .bind(input.points_type)
        .bind(input.enabled)
        .execute(&mut *tx)
        .await?
        .last_insert_id();
        for (index, item) in items.iter().enumerate() {
            sqlx::query(
                "INSERT INTO catalog_offer_products (offer_id, position, product_type, furniture_id, amount)
                 VALUES (?, ?, 'furni', ?, ?)",
            )
            .bind(id)
            .bind(index as i32)
            .bind(item.furniture_id)
            .bind(item.amount)
            .execute(&mut *tx)
            .await?;
        }
        append_offer(&mut tx, input.page_id, id).await?;
        tx.commit().await?;
        Ok(format!("page {}, bundle {id}", input.page_id))
    }
}
