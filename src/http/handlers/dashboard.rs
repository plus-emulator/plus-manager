use laravel::inertia::Page;

#[laravel::auth::page(home)]
pub async fn show() -> laravel::Result<Page> {
    laravel::abort!(501)
}
