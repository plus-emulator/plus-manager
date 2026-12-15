use std::collections::BTreeMap;

use super::{HotelError, MySqlConnection, Result, unavailable};

pub(super) const TABLE: &str = "catalog_offer_products";

pub(super) fn target(name: &str) -> Option<&'static str> {
    match name {
        "furniture_id" => Some("furni"),
        "effect_id" => Some("effect"),
        "badge_code" => Some("badge"),
        "bot_preset_id" => Some("bot"),
        "pet_type" => Some("pet"),
        "habbicon_id" => Some("habbicon"),
        _ => None,
    }
}

pub(super) struct Offers {
    source: i32,
    destination: i32,
}

impl Offers {
    pub(super) async fn lock(
        conn: &mut MySqlConnection,
        keys: &BTreeMap<String, String>,
        destination: Option<&str>,
        moving: bool,
    ) -> Result<Self> {
        let current = keys.get("offer_id").ok_or_else(unavailable)?;
        let source = current.parse().map_err(|_| unavailable())?;
        let destination = destination.unwrap_or(current).parse().map_err(|_| unavailable())?;
        let offers = sqlx::query_as::<_, (i32, bool, bool)>(
            "SELECT o.id, o.enabled, l.offer_id IS NOT NULL FROM catalog_offers o
             LEFT JOIN catalog_offer_limited l ON l.offer_id=o.id
             WHERE o.id IN (?, ?) ORDER BY o.id FOR UPDATE",
        )
        .bind(source)
        .bind(destination)
        .fetch_all(conn)
        .await?;
        if offers.len() != 1 + usize::from(source != destination) {
            return Err(HotelError::Content("Choose an existing offer.".into()));
        }
        if offers.iter().any(|&(_, _, limited)| limited) {
            return Err(HotelError::Content(
                "Limited offers keep their original products.".into(),
            ));
        }
        if moving && offers.iter().any(|&(_, enabled, _)| enabled) {
            return Err(HotelError::Content(
                "Disable the affected offers before moving a product.".into(),
            ));
        }
        Ok(Self { source, destination })
    }

    pub(super) async fn verify(&self, conn: &mut MySqlConnection) -> Result<()> {
        let products = sqlx::query_as::<_, (i32, String, bool)>(
            "SELECT offer_id, product_type,
                (product_type='furni') = (furniture_id IS NOT NULL)
                AND (product_type='effect') = (effect_id IS NOT NULL)
                AND (product_type='badge') = (badge_code IS NOT NULL)
                AND (product_type='bot') = (bot_preset_id IS NOT NULL)
                AND (product_type='pet') = (pet_type IS NOT NULL)
                AND (product_type='habbicon') = (habbicon_id IS NOT NULL)
                AND (product_type NOT IN ('badge', 'habbicon') OR amount=1)
             FROM catalog_offer_products WHERE offer_id IN (?, ?) FOR UPDATE",
        )
        .bind(self.source)
        .bind(self.destination)
        .fetch_all(conn)
        .await?;
        if products.iter().any(|(_, _, valid)| !valid) {
            return Err(HotelError::Content(
                "Match each product to its type. Badges and habbicons need an amount of 1.".into(),
            ));
        }
        for offer in [self.source, self.destination] {
            let kinds: Vec<_> = products
                .iter()
                .filter(|(id, _, _)| *id == offer)
                .map(|(_, kind, _)| kind.as_str())
                .collect();
            if kinds.is_empty() {
                return Err(HotelError::Content("Leave at least one product in each offer.".into()));
            }
            if kinds.len() > 1
                && (!kinds.contains(&"furni") || kinds.iter().any(|&kind| !matches!(kind, "furni" | "badge")))
            {
                return Err(HotelError::Content(
                    "A bundle needs furniture. You can also include badges.".into(),
                ));
            }
        }
        Ok(())
    }
}

pub(super) fn save_error(error: sqlx::Error) -> HotelError {
    let Some(db) = error.as_database_error() else {
        return error.into();
    };
    let message = if db.is_unique_violation() {
        "Another product already uses this position. Choose a free position."
    } else if db.is_foreign_key_violation() {
        "Check that the selected product and offer exist."
    } else if db.is_check_violation() {
        "Set the field that matches the product type and clear the other references."
    } else {
        return super::edit::rejected(error);
    };
    HotelError::Content(message.into())
}
