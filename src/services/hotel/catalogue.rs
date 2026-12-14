mod access;
mod artwork;
mod placements;
mod tree;

use super::{Hotel, HotelError, Result};
use crate::services::assets::Assets;
pub use access::CatalogueRole;
use artwork::ImageChanges;
pub use artwork::PageArtwork;
pub use placements::{Bundle, MoveOffers, OfferPrices, Removal};
use serde::Serialize;
use sqlx::{FromRow, MySql, MySqlConnection, QueryBuilder};
pub use tree::{MovePage, SortPages};

#[derive(Serialize, FromRow)]
struct Page {
    id: i32,
    caption: String,
    icon: i32,
    layout: String,
    required_permission: Option<String>,
    header: Option<String>,
    teaser: Option<String>,
    secondary: Option<String>,
    offer_count: i64,
    can_delete: bool,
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
    position: i32,
    #[sqlx(skip)]
    products: Vec<Product>,
}

#[derive(Serialize, FromRow)]
struct Product {
    #[serde(skip)]
    offer_id: i32,
    kind: String,
    furniture_id: Option<u32>,
    badge_code: Option<String>,
    item_name: Option<String>,
    public_name: Option<String>,
    amount: u32,
    extra_param: String,
}

#[derive(Serialize, FromRow)]
pub struct FurnitureChoice {
    id: u32,
    item_name: String,
    public_name: Option<String>,
}

#[derive(Serialize)]
pub struct Catalogue {
    pages: Vec<Page>,
    selected: Option<i32>,
    offers: Vec<Offer>,
    more: bool,
    next_offer_id: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PageDetails {
    #[validate(required, max_length(128))]
    caption: String,
    parent_id: Option<i32>,
    position: i32,
    visible: bool,
    icon: Option<i32>,
    enabled: Option<bool>,
    #[validate(max_length(2000))]
    image_changes: Option<String>,
    #[validate(max_length(191))]
    minimum_role: Option<String>,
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

async fn lock_page(conn: &mut MySqlConnection, id: i32) -> Result<Option<String>> {
    sqlx::query_scalar("SELECT required_permission FROM catalog_pages WHERE id=? AND catalog_mode='NORMAL' FOR UPDATE")
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(missing_page)
}

async fn append_offer(conn: &mut MySqlConnection, page_id: i32, offer_id: u64) -> Result<()> {
    sqlx::query(
        "INSERT INTO catalog_page_offers (page_id, offer_id, position)
         SELECT ?, ?, COALESCE(MAX(position), -1) + 1 FROM catalog_page_offers WHERE page_id=?",
    )
    .bind(page_id)
    .bind(offer_id)
    .bind(page_id)
    .execute(conn)
    .await?;
    Ok(())
}

impl Hotel {
    pub async fn catalogue(&self, selected: Option<i32>, offset: u32, search: &str) -> Result<Catalogue> {
        let mut tx = self.pool()?.begin_with("START TRANSACTION READ ONLY").await?;
        let pages = sqlx::query_as::<_, Page>(
            "SELECT p.id, p.caption, p.icon, p.layout, p.position, p.visible, p.enabled, p.parent_id, p.required_permission,
                    NULLIF(i.image,'') AS header, NULLIF(t.image,'') AS teaser, NULLIF(s.image,'') AS secondary,
                    (SELECT COUNT(*) FROM catalog_page_offers a WHERE a.page_id=p.id) AS offer_count,
                    NOT EXISTS(SELECT 1 FROM catalog_pages child WHERE child.parent_id=p.id)
                     AND NOT EXISTS(SELECT 1 FROM catalog_page_images img WHERE img.page_id=p.id)
                     AND NOT EXISTS(SELECT 1 FROM catalog_page_texts t WHERE t.page_id=p.id)
                     AND NOT EXISTS(SELECT 1 FROM catalog_page_offers o WHERE o.page_id=p.id) AS can_delete
             FROM catalog_pages p
             LEFT JOIN catalog_page_images i ON i.page_id=p.id AND i.slot=0
             LEFT JOIN catalog_page_images t ON t.page_id=p.id AND t.slot=1
             LEFT JOIN catalog_page_images s ON s.page_id=p.id AND s.slot=2
             WHERE p.catalog_mode='NORMAL' ORDER BY p.position,p.id",
        )
        .fetch_all(&mut *tx)
        .await?;
        let selected = selected
            .filter(|id| pages.iter().any(|page| page.id == *id))
            .or_else(|| {
                pages
                    .iter()
                    .find(|p| p.parent_id.is_none())
                    .or(pages.first())
                    .map(|p| p.id)
            });
        let term = search.trim();
        let mut offers = sqlx::query_as::<_, Offer>(
            "SELECT o.id, o.localization_key AS name, o.cost_credits AS credits,
                    o.cost_points AS points, o.points_type, o.enabled, p.position,
                    (SELECT COUNT(*) FROM catalog_page_offers a WHERE a.offer_id=o.id) AS placements
             FROM catalog_page_offers p
             JOIN catalog_offers o ON o.id=p.offer_id
             WHERE p.page_id=? AND (?='' OR o.id=? OR LOCATE(?,o.localization_key)>0 OR EXISTS (
                SELECT 1 FROM catalog_offer_products prod LEFT JOIN furniture f ON f.id=prod.furniture_id
                WHERE prod.offer_id=o.id AND (LOCATE(?,f.item_name)>0 OR LOCATE(?,f.public_name)>0 OR LOCATE(?,prod.badge_code)>0)
             ))
             ORDER BY p.position, o.id LIMIT 41 OFFSET ?",
        )
        .bind(selected)
        .bind(term)
        .bind(term.parse::<i32>().ok())
        .bind(term)
        .bind(term)
        .bind(term)
        .bind(term)
        .bind(offset)
        .fetch_all(&mut *tx)
        .await?;
        let next_offer_id = offers.get(40).map(|offer| offer.id);
        offers.truncate(40);
        if !offers.is_empty() {
            let mut query = QueryBuilder::<MySql>::new(
                "SELECT p.offer_id,p.product_type AS kind,p.furniture_id,p.badge_code,p.amount,p.extra_param,
                        f.item_name,f.public_name
                 FROM catalog_offer_products p LEFT JOIN furniture f ON f.id=p.furniture_id
                 WHERE p.offer_id IN (",
            );
            let mut ids = query.separated(",");
            for offer in &offers {
                ids.push_bind(offer.id);
            }
            query.push(") ORDER BY p.offer_id,p.position");
            for product in query
                .build_query_as::<Product>()
                .persistent(false)
                .fetch_all(&mut *tx)
                .await?
            {
                if let Some(offer) = offers.iter_mut().find(|o| o.id == product.offer_id) {
                    offer.products.push(product);
                }
            }
        }
        tx.commit().await?;
        Ok(Catalogue {
            pages,
            selected,
            offers,
            more: next_offer_id.is_some(),
            next_offer_id,
        })
    }

    pub async fn catalogue_furniture(&self, search: &str) -> Result<Vec<FurnitureChoice>> {
        let term = search.trim();
        let id = term.parse::<u32>().ok();
        Ok(sqlx::query_as(
            "SELECT id, item_name, public_name FROM furniture WHERE type IN ('s','i')
             AND (?='' OR id=? OR LOCATE(?,item_name)>0 OR LOCATE(?,public_name)>0)
             ORDER BY id=? DESC, id LIMIT 30",
        )
        .bind(term)
        .bind(id)
        .bind(term)
        .bind(term)
        .bind(id)
        .fetch_all(self.pool()?)
        .await?)
    }

    pub async fn create_page(&self, details: &PageDetails, assets: &Assets) -> Result<String> {
        let changes = ImageChanges::validate(details, assets).await?;
        let mut tx = self.pool()?.begin().await?;
        let parent_permission = match details.parent_id {
            Some(id) => lock_page(&mut tx, id).await?,
            None => None,
        };
        let permission = details.permission(&mut tx, parent_permission).await?;
        let result = sqlx::query(
            "INSERT INTO catalog_pages (caption,parent_id,position,visible,icon,enabled,required_permission) VALUES (?,?,?,?,?,?,?)",
        )
        .bind(&details.caption)
        .bind(details.parent_id)
        .bind(details.position)
        .bind(details.visible)
        .bind(details.icon.unwrap_or_default())
        .bind(details.enabled.unwrap_or(true))
        .bind(permission)
        .execute(&mut *tx)
        .await?;
        let id = i32::try_from(result.last_insert_id()).map_err(|_| HotelError::Conflict)?;
        changes.save(&mut tx, id).await?;
        tx.commit().await?;
        Ok(id.to_string())
    }

    pub async fn edit_page(&self, id: i32, details: &PageDetails, assets: &Assets) -> Result<String> {
        let changes = ImageChanges::validate(details, assets).await?;
        let mut tx = self.pool()?.begin().await?;
        let current = lock_page(&mut tx, id).await?;
        let permission = details.permission(&mut tx, current).await?;
        sqlx::query(
            "UPDATE catalog_pages SET caption=?,position=?,visible=?,icon=COALESCE(?,icon),enabled=COALESCE(?,enabled),required_permission=?
              WHERE id=? AND catalog_mode='NORMAL'",
        )
        .bind(&details.caption)
        .bind(details.position)
        .bind(details.visible)
        .bind(details.icon)
        .bind(details.enabled)
        .bind(permission)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        changes.save(&mut tx, id).await?;
        tx.commit().await?;
        Ok(id.to_string())
    }

    pub async fn create_offer(&self, price: &Pricing, page: i32, furniture: u32) -> Result<String> {
        let mut tx = self.pool()?.begin().await?;
        lock_page(&mut tx, page).await?;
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
        append_offer(&mut tx, page, offer).await?;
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
