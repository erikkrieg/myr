//! Build identity shared by standalone language tools.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REVISION: &str = match option_env!("MYR_BUILD_REVISION") {
    Some(value) => value,
    None => "development",
};
pub fn version() -> String {
    format!(
        "{VERSION} ({REVISION}; catalog {})",
        crate::catalog::VERSION
    )
}
