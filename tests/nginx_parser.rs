//! A stack overflow aborts the whole test binary, so these tests have a file of their own.

use app::services::nginx::sites;

fn names(text: &str) -> Vec<String> {
    sites(text).into_iter().flat_map(|site| site.names).collect()
}

#[test]
fn a_deeply_nested_block_is_skipped_without_a_crash() {
    let deep = format!("{}{}", "x {".repeat(200_000), "}".repeat(200_000));
    let text = format!("server {{ server_name a.example; }}\n{deep}\nserver {{ server_name b.example; }}\n");

    assert_eq!(names(&text), ["a.example", "b.example"]);
}

#[test]
fn an_unclosed_deeply_nested_block_does_not_crash() {
    let text = format!("server {{ server_name a.example; }}\n{}", "{".repeat(200_000));

    assert_eq!(names(&text), ["a.example"]);
}
