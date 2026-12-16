//! Build identity shared by standalone language tools.
/// Package version of `myr-language` used to build the tool.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Build revision from `MYR_BUILD_REVISION`, or `development` if unset at compile time.
pub const REVISION: &str = match option_env!("MYR_BUILD_REVISION") {
    Some(value) => value,
    None => "development",
};
/// Formats the package version, build revision, and supported catalog format for display.
pub fn version() -> String {
    format!(
        "{VERSION} ({REVISION}; catalog {})",
        crate::catalog::VERSION
    )
}
