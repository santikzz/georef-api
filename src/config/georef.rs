use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Georef {
    /// The folder of the georef bulk files (`<dataset>.ndjson`).
    #[env("GEOREF_BULK_URL", default = "https://infra.datos.gob.ar/georef")]
    pub bulk_url: String,
}
