# Third-party notices

The built-in theme collection includes colors adapted from the Catppuccin
Mocha and Latte palettes and Dracula Classic. Keep the original
[Catppuccin notice](crates/myr-layout/licenses/Catppuccin.txt) and
[Dracula notice](crates/myr-layout/licenses/Dracula.txt) with distributions
that include them. The [Neovim runtime](editors/neovim) is first-party.

Screenshots show rendered examples. Font files are not included. Regenerate
images with a font installed and licensed for that use on the capture machine.

Cargo dependencies keep their own licenses. Before shipping a binary, review
the dependency graph for its target and features, include applicable notices,
and verify the extracted archive. A lockfile alone lists more packages than
a particular build may contain. Follow the [standalone verification procedure](docs/artifact-checks.md)
to collect and check the dependency inventory for the two language tools.
