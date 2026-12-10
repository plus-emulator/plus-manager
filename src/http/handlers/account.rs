use laravel::inertia::Page;

pub async fn edit() -> laravel::Result<Page> {
    laravel::abort!(501)
}
