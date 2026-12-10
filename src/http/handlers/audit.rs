use laravel::inertia::Page;

pub async fn index() -> laravel::Result<Page> {
    laravel::abort!(501)
}
