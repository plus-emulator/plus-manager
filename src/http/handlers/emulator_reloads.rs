use laravel::prelude::*;

pub async fn store() -> laravel::Result<Redirect> {
    laravel::abort!(501)
}
