#[cfg(feature = "layout-config")]
include!("directory.rs");

#[cfg(all(test, feature = "layout-config"))]
mod tests;

#[cfg(not(feature = "layout-config"))]
fn main() -> Result<(), &'static str> {
    Err("The directory example needs --features layout-config")
}
