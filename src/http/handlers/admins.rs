use laravel::inertia::Page;
use laravel::prelude::*;

pub async fn index() -> laravel::Result<Page> {
    laravel::abort!(501)
}

pub async fn store() -> laravel::Result<Redirect> {
    laravel::abort!(501)
}

pub async fn update() -> laravel::Result<Redirect> {
    laravel::abort!(501)
}

pub async fn destroy() -> laravel::Result<Redirect> {
    laravel::abort!(501)
}
