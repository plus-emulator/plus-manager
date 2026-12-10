use laravel::inertia::Page;

pub async fn show() -> laravel::Result<Page> {
    laravel::abort!(501)
}
