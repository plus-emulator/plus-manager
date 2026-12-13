use laravel::config::Section;

#[derive(Clone, Section)]
pub struct ContentConfig {
    #[env("HOTEL_FILES_PATH")]
    pub hotel_files: Option<String>,
    #[env("FIGURE_XML_PATH")]
    pub figure_xml: Option<String>,
    #[env("HAB_CONVERTER")]
    pub converter: Option<String>,
    #[env("HABBOASSETS_TOKEN")]
    pub token: Option<String>,
}

#[derive(Clone, Section)]
pub struct HotelConfig {
    #[env("HOTEL_DATABASE_URL")]
    pub url: Option<String>,
    #[env("BROWSER_DATABASE_URL")]
    pub browser_url: Option<String>,
}
