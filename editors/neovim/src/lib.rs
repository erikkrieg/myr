//! Neovim syntax assets embedded by Myr's optional config editor integration.
/// Neovim runtime files as `(relative_path, contents)` pairs for a temporary editor session.
pub const SESSION_FILES: &[(&str, &str)] = &[
    ("syntax/myr.vim", include_str!("../syntax/myr.vim")),
    ("ftdetect/myr.vim", include_str!("../ftdetect/myr.vim")),
    ("session.lua", include_str!("../session.lua")),
];
