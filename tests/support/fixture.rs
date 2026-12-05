use std::error::Error;
use std::path::{Path, PathBuf};

use brul_codegen::{Capabilities, commands, generate_with};

pub fn fixture(base: &Path, name: &str) -> PathBuf {
    base.join(name)
}

pub fn module(base: &Path, name: &str) -> Result<brul_codegen::emit::Module, Box<dyn Error>> {
    let dir = fixture(base, name);
    let input = dir.join("input.brul");
    let commands_path = dir.join("commands.txt");
    let mut capabilities = Capabilities::from_entry(&input, &dir)?;
    if commands_path.is_file() {
        capabilities.commands = commands::read(&commands_path)?;
    }
    Ok(generate_with(&input, &capabilities)?)
}
