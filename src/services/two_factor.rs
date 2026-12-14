use laravel::crypt;
use laravel::db::{self, col, values};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;
use sha2::{Digest, Sha256};
use totp_rs::{Builder, Secret, Totp};

use crate::models::User;

pub enum Access {
    Allowed,
    Enroll,
    Challenge(String),
}

impl Access {
    pub async fn for_user(user_id: u64, session: &Session) -> laravel::Result<Self> {
        let factor: Option<String> = db::table("two_factors")
            .filter(col("user_id").eq(user_id))
            .value("secret")
            .await?;
        if let Some(secret) = factor {
            if session.get::<(u64, String)>("two_factor.verified") == Some((user_id, digest(&secret))) {
                return Ok(Self::Allowed);
            }
            return Ok(Self::Challenge(secret));
        }
        Ok(if required().await? { Self::Enroll } else { Self::Allowed })
    }

    pub fn blocked(&self) -> bool {
        !matches!(self, Self::Allowed)
    }
}

pub async fn required() -> laravel::Result<bool> {
    db::table("two_factor_policy").exists().await
}

pub async fn set_required(required: bool) -> laravel::Result<()> {
    if required {
        db::table("two_factor_policy")
            .insert_or_ignore(values! { id: 1 })
            .await?;
    } else {
        db::table("two_factor_policy").filter(col("id").eq(1)).delete().await?;
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Setup {
    secret: String,
    qr: String,
}

fn pending(user: &User, session: &Session) -> laravel::Result<Option<String>> {
    let Some(payload) = session.get::<String>("two_factor.pending") else {
        return Ok(None);
    };
    let (id, secret): (u64, String) = crypt::decrypt(&payload)?;
    Ok((id == user.id).then_some(secret))
}

fn generator(user: &User, secret: Option<String>) -> laravel::Result<Totp> {
    let mut builder = Builder::new()
        .with_issuer(Some("Plus Manager"))
        .with_account_name(user.username.as_str());
    if let Some(secret) = secret {
        builder = builder.with_secret(Secret::try_from_base32(secret)?);
    }
    Ok(builder.build()?)
}

pub fn setup(user: &User, session: &Session) -> laravel::Result<Setup> {
    let generator = generator(user, pending(user, session)?)?;
    let secret = generator.secret().to_base32();
    session.put("two_factor.pending", crypt::encrypt((user.id, &secret))?);
    Ok(Setup {
        secret,
        qr: format!("data:image/png;base64,{}", generator.to_qr_base64()?),
    })
}

pub async fn enroll(user: &User, session: &Session, code: &str) -> laravel::Result<(String, Vec<String>)> {
    let Some(key) = pending(user, session)? else {
        invalid!(code => "Reload this page to start setup.");
    };
    let Some(step) = generator(user, Some(key.clone()))?.check_current(code) else {
        invalid!(code => "Enter the current six-digit code from your authenticator app.");
    };
    let secret = crypt::encrypt_string(&key)?;
    let codes: Vec<_> = (0..8)
        .map(|_| digest(&laravel::str::random(32))[..20].to_ascii_uppercase())
        .collect();
    db::transaction(async |_| {
        if db::table("two_factors")
            .insert_or_ignore(values! { user_id: user.id, secret: &secret, last_step: step })
            .await?
            != 1
        {
            invalid!(code => "This account already has an authenticator. Reload to verify.");
        }
        db::table("two_factor_recovery_codes")
            .insert(
                codes
                    .iter()
                    .map(|code| values! { user_id: user.id, digest: digest(code) })
                    .collect::<Vec<_>>(),
            )
            .await?;
        Ok(())
    })
    .await?;
    Ok((secret, codes))
}

pub enum Verification {
    Authenticator,
    Recovery,
    Denied,
}

pub async fn verify(user: &User, secret: &str, code: &str) -> laravel::Result<Verification> {
    if code.len() == 20 && code.bytes().all(|c| c.is_ascii_hexdigit()) {
        let deleted = db::table("two_factor_recovery_codes")
            .filter(col("user_id").eq(user.id) & col("digest").eq(digest(&code.to_ascii_uppercase())))
            .delete()
            .await?;
        if deleted == 1 {
            return Ok(Verification::Recovery);
        }
    } else if let Some(step) = generator(user, Some(crypt::decrypt_string(secret)?))?.check_current(code) {
        let changed = db::table("two_factors")
            .filter(col("user_id").eq(user.id) & col("secret").eq(secret) & col("last_step").lt(step))
            .update(values! { last_step: step })
            .await?;
        if changed == 1 {
            return Ok(Verification::Authenticator);
        }
    }
    Ok(Verification::Denied)
}

fn digest(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

pub fn verified(user: &User, session: &Session, secret: &str) -> laravel::Result<()> {
    session.regenerate()?;
    session.forget("two_factor");
    session.put("two_factor.verified", (user.id, digest(secret)));
    Ok(())
}
