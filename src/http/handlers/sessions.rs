use laravel::inertia::Page;
use laravel::prelude::*;

#[laravel::auth::page(login)]
pub async fn create() -> laravel::Result<Page> {
    laravel::abort!(501)
}

pub async fn store() -> laravel::Result<Redirect> {
    laravel::abort!(501)
}

pub async fn destroy() -> laravel::Result<Redirect> {
    laravel::abort!(501)
}
