use std::error::Error;
use std::path::{Path, PathBuf};

use brul_codegen::{Capabilities, commands, generate as generate_module, generate_with};

pub fn fixture(base: &Path, name: &str) -> PathBuf {
    base.join(name)
}

pub fn module(base: &Path, name: &str) -> Result<brul_codegen::emit::Module, Box<dyn Error>> {
    let dir = fixture(base, name);
    let input = dir.join("input.brul");
    let commands_path = dir.join("commands.txt");
    let module = if commands_path.is_file() {
        let capabilities =
            Capabilities::discover_with_commands(&dir, commands::read(&commands_path)?)?;
        generate_with(&input, &capabilities)?
    } else {
        generate_module(&input, &dir)?
    };
    Ok(module)
}
