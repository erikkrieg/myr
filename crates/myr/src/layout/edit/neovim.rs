use super::EditBuffer;
use std::{ffi::OsStr, fs, io, path::Path, process::Command};

const STARTUP: &str = "lua dofile(vim.env.TUI_LAYOUT_NVIM_RUNTIME .. '/session.lua')";

pub(super) fn command(
    buffer: &EditBuffer,
    editor: &str,
    setting: Option<&OsStr>,
) -> io::Result<Command> {
    let original = crate::editor::command_at(editor, &buffer.path(), 1, 1)?;
    let program = Path::new(original.get_program()).file_name();
    if setting == Some(OsStr::new("0"))
        || !matches!(program.and_then(OsStr::to_str), Some("nvim" | "nvim.exe"))
    {
        return Ok(original);
    }
    let runtime = buffer.temporary.path().join("neovim");
    for (name, text) in myr_neovim::SESSION_FILES {
        let path = runtime.join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, text)?;
    }
    // Run after the user's init and buffer load, before their +LINE/-c arguments.
    let mut command = Command::new(original.get_program());
    command
        .args(["-c", STARTUP])
        .args(original.get_args())
        .env("TUI_LAYOUT_NVIM_RUNTIME", runtime);
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::EditScope;

    #[test]
    fn recognized_editors_keep_arguments_and_runtime_lives_with_the_buffer() {
        let app = super::super::tests::application();
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("user.myr");
        let buffer = app
            .prepare_buffer(&destination, EditScope::File, None)
            .unwrap();
        let runtime = buffer.path().with_file_name("neovim");
        for editor in ["nvim -f", "'/path with spaces/nvim' -- {file}", "nvim.exe"] {
            let original = crate::editor::command_at(editor, &buffer.path(), 1, 1).unwrap();
            let command = command(&buffer, editor, None).unwrap();
            assert_eq!(command.get_program(), original.get_program());
            assert_eq!(
                command.get_args().skip(2).collect::<Vec<_>>(),
                original.get_args().collect::<Vec<_>>()
            );
            assert_eq!(
                command.get_args().take(2).collect::<Vec<_>>(),
                ["-c", STARTUP]
            );
            assert_eq!(
                command.get_envs().collect::<Vec<_>>(),
                [(
                    OsStr::new("TUI_LAYOUT_NVIM_RUNTIME"),
                    Some(runtime.as_os_str())
                )]
            );
            assert!(runtime.join("syntax/myr.vim").is_file());
            assert!(runtime.join("ftdetect/myr.vim").is_file());
            assert!(runtime.join("session.lua").is_file());
        }
        assert!(!destination.exists());
        drop(buffer);
        assert!(!runtime.exists());
    }

    #[test]
    fn recoverable_drafts_isolate_generated_runtime_from_existing_editor_files() {
        let app = super::super::tests::application();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("recovery");
        let buffer = app
            .prepare_recoverable_buffer(dir.path().join("user.myr"), EditScope::File, None, &root)
            .unwrap();
        let unrelated = root.join("neovim");
        fs::create_dir(&unrelated).unwrap();
        fs::write(unrelated.join("session.lua"), "original").unwrap();
        let runtime = buffer.temporary.path().join("neovim");
        let launched = command(&buffer, "nvim", None).unwrap();
        assert!(
            launched
                .get_envs()
                .any(|(_, path)| path == Some(runtime.as_os_str()))
        );
        assert!(runtime.join("syntax/myr.vim").is_file());
        drop(buffer);
        assert!(!runtime.exists());
        let reopened = app
            .prepare_recoverable_buffer(dir.path().join("user.myr"), EditScope::File, None, &root)
            .unwrap();
        reopened.clear_recovery().unwrap();
        assert_eq!(
            fs::read_to_string(unrelated.join("session.lua")).unwrap(),
            "original"
        );
        assert!(!reopened.path().exists());
        assert!(root.join("session.lock").is_file());
        reopened.clear_recovery().unwrap();
    }

    #[test]
    fn opt_out_and_other_editors_leave_commands_and_draft_directory_alone() {
        let app = super::super::tests::application();
        let dir = tempfile::tempdir().unwrap();
        let buffer = app
            .prepare_buffer(dir.path().join("user.myr"), EditScope::File, None)
            .unwrap();
        for (editor, setting) in [
            ("nvim -f", Some(OsStr::new("0"))),
            ("vim", None),
            ("env nvim", None),
            ("nvim-wrapper", None),
            ("code --wait --goto {file}:{line}:{column}", None),
        ] {
            let original = crate::editor::command_at(editor, &buffer.path(), 1, 1).unwrap();
            let command = command(&buffer, editor, setting).unwrap();
            assert_eq!(command.get_program(), original.get_program());
            assert_eq!(
                command.get_args().collect::<Vec<_>>(),
                original.get_args().collect::<Vec<_>>()
            );
            assert_eq!(command.get_envs().count(), 0);
            assert!(!buffer.path().with_file_name("neovim").exists());
        }
    }
}
