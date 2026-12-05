use std::fs;
use std::path::Path;

use brul_syntax::ast::Position;
use brul_syntax::error::Error;
use syn::Item;

use brul_syntax::style::Theme;

use crate::capability::CapabilityTable;
use crate::commands::Commands;

#[derive(Clone, Debug)]
pub struct Capabilities {
    pub commands: Commands,
    pub specs: CapabilityTable,
    pub palette: Vec<Theme>,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            commands: Commands::new(),
            specs: crate::capability::builtins(),
            palette: crate::palette::themes(),
        }
    }
}

impl Capabilities {
    pub fn discover(root: &Path) -> Result<Self, Error> {
        let dir = root.join("src");
        let commands = if dir.is_dir() {
            crate::commands::collect(&dir)?
        } else {
            Commands::new()
        };
        Self::discover_with_commands(root, commands)
    }

    pub fn discover_with_commands(root: &Path, commands: Commands) -> Result<Self, Error> {
        let dir = root.join("src");
        let mut specs = crate::capability::builtins();
        if dir.is_dir() {
            let sources = crate::commands::rust_sources(&dir).map_err(|error| {
                at(format!(
                    "cannot read '{}': {}",
                    dir.display(),
                    crate::diagnostics::io_reason(&error)
                ))
            })?;
            for path in sources {
                let source = fs::read_to_string(&path).map_err(|error| {
                    at(format!(
                        "cannot read '{}': {}",
                        path.display(),
                        crate::diagnostics::io_reason(&error)
                    ))
                })?;
                let file = syn::parse_file(&source).map_err(|error| at(error.to_string()))?;
                for item in &file.items {
                    let Item::Fn(function) = item else {
                        continue;
                    };
                    if brul_capability::is_widget(function) {
                        crate::capability::collect_into(&mut specs, function)?;
                    }
                }
            }
        }
        Ok(Self {
            commands,
            specs,
            palette: crate::palette::themes(),
        })
    }

    pub fn from_entry(entry: &Path, root: &Path) -> Result<Self, Error> {
        let mut capabilities = Self::discover(root)?;
        let text = fs::read_to_string(entry).map_err(|error| {
            crate::error_at(
                Position { line: 1, column: 1 },
                format!(
                    "cannot read '{}': {}",
                    entry.display(),
                    crate::diagnostics::io_reason(&error)
                ),
            )
        })?;
        let source = crate::parse_source(&text)?;
        let palette = if source.stylesheet.themes.is_empty() {
            &capabilities.palette
        } else {
            &source.stylesheet.themes
        };
        let registry = crate::loader::resolve(&source.uses, entry.parent(), palette)?;
        let own = crate::loader::attaches_for(&source.uses, entry)?;
        for (name, spec) in own.iter().chain(
            registry
                .definitions
                .iter()
                .flat_map(|definition| definition.attaches.iter()),
        ) {
            capabilities.specs.insert(name.clone(), spec.clone());
        }
        Ok(capabilities)
    }
}

fn at(message: impl Into<String>) -> Error {
    crate::error_at(Position { line: 1, column: 1 }, message)
}
