pub mod assets;
pub mod backups;
pub mod clothing;
mod config_file;
pub mod firewall;
pub mod habbo_assets;
pub mod hotel;
pub mod maintenance;
pub mod nginx;
pub mod packages;
pub mod rcon;
pub mod resources;
pub mod system;
pub mod system_helper;
pub mod two_factor;

fn command_args(command: Option<&str>) -> Option<Vec<String>> {
    let args: Vec<_> = command?.split_whitespace().map(str::to_owned).collect();
    (!args.is_empty()).then_some(args)
}

fn command_failure(error_output: &str, fallback: String) -> String {
    const MAX_ERROR_BYTES: usize = 4096;
    let output = error_output.trim();
    if output.is_empty() {
        return fallback;
    }
    if output.len() <= MAX_ERROR_BYTES {
        return output.to_owned();
    }

    let end = output.floor_char_boundary(MAX_ERROR_BYTES - 3);
    format!("{}...", &output[..end])
}

fn config_pairs<'a, T>(setting: &'static str, list: &'a str, parse: impl Fn(&'a str, &'a str) -> Option<T>) -> Vec<T> {
    list.split(',')
        .enumerate()
        .filter(|(_, item)| !item.trim().is_empty())
        .filter_map(|(index, item)| {
            let value = item
                .split_once('=')
                .and_then(|(key, value)| parse(key.trim(), value.trim()));
            if value.is_none() {
                tracing::warn!(setting, entry = index + 1, "ignoring invalid configuration entry");
            }
            value
        })
        .collect()
}
