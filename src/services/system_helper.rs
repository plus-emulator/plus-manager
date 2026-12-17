use std::path::PathBuf;

pub struct Helper {
    state_dir: PathBuf,
    sites_dir: PathBuf,
}

impl Helper {
    pub fn new(state_dir: PathBuf, sites_dir: PathBuf) -> Self {
        Self { state_dir, sites_dir }
    }

    pub async fn handle(&self, _request: &str) -> String {
        let _ = (&self.state_dir, &self.sites_dir);
        todo!()
    }
}
