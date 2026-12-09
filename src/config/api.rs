use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Api {
    /// the requests that one token can make in a minute.
    #[env("GEOREF_RATE_LIMIT_PER_MINUTE", default = 600)]
    pub rate_limit_per_minute: u32,
}
