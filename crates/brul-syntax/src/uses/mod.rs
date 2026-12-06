mod rule;

use std::ops::{Deref, DerefMut};

use crate::error::{Error, Expected};
use crate::lexer::{self, Punct, TokenStream};

pub use rule::Rule;

#[derive(Debug, Clone, PartialEq)]
pub struct Use {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resource {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(
    serialize_all = "lowercase",
    parse_err_ty = Error,
    parse_err_fn = unknown_use_service
)]
pub enum ServiceKind {
    Palette,
}

impl ServiceKind {
    pub const ALL: &'static [&'static str] = &["palette"];
}

fn unknown_use_service(value: &str) -> Error {
    Error::UnknownUseService {
        name: value.to_owned(),
        available: ServiceKind::ALL.join(", "),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Service {
    pub kind: ServiceKind,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Attach {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Export {
    pub path: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Block {
    pub uses: Vec<Use>,
    pub resources: Vec<Resource>,
    pub services: Vec<Service>,
    pub attaches: Vec<Attach>,
    pub exports: Vec<Export>,
}

pub fn parse(source: &str) -> Result<Block, Error> {
    let tokens = lexer::tokenize(source)?;
    let mut parser = Parser {
        stream: TokenStream::new(source, tokens),
    };
    let mut block = Block::default();
    while !parser.at_end()? {
        if parser.at_keyword("resource")? {
            block.resources.push(parser.resource_item()?);
        } else if parser.at_keyword("use")? {
            block.services.push(parser.service_item()?);
        } else if parser.at_punct(Punct::At)? {
            parser.at_item(&mut block)?;
        } else {
            block.uses.push(parser.use_item()?);
        }
    }
    Ok(block)
}

struct Parser<'a> {
    stream: TokenStream<'a>,
}

impl<'a> Deref for Parser<'a> {
    type Target = TokenStream<'a>;

    fn deref(&self) -> &Self::Target {
        &self.stream
    }
}

impl DerefMut for Parser<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.stream
    }
}

impl Parser<'_> {
    fn use_item(&mut self) -> Result<Use, Error> {
        self.expect_keyword("import")?;
        let name = self.ident(Expected::Word("import name"))?;
        self.expect_keyword("from")?;
        let path = self.string(Expected::Word("import path"))?;
        self.expect_punct(Punct::Semicolon, Punct::Semicolon)?;
        Ok(Use { name, path })
    }

    fn resource_item(&mut self) -> Result<Resource, Error> {
        self.expect_keyword("resource")?;
        let name = self.ident(Expected::Word("resource name"))?;
        self.expect_keyword("from")?;
        let path = self.string(Expected::Word("resource path"))?;
        self.expect_punct(Punct::Semicolon, Punct::Semicolon)?;
        Ok(Resource { name, path })
    }

    fn service_item(&mut self) -> Result<Service, Error> {
        self.expect_keyword("use")?;
        self.expect_punct(Punct::At, Punct::At)?;
        let span = self.peek()?.span;
        let name = self.ident(Expected::Word("use service"))?;
        let kind = name
            .parse::<ServiceKind>()
            .map_err(|error| self.error(span, error))?;
        self.expect_keyword("from")?;
        let path = self.string(Expected::Word("use service path"))?;
        self.expect_punct(Punct::Semicolon, Punct::Semicolon)?;
        Ok(Service { kind, path })
    }

    fn at_item(&mut self, block: &mut Block) -> Result<(), Error> {
        self.expect_punct(Punct::At, Punct::At)?;
        let span = self.peek()?.span;
        let name = self.ident(Expected::Word("'@attach' or '@export'"))?;
        match name.as_str() {
            "attach" => block.attaches.push(self.attach_item()?),
            "export" => block.exports.push(self.export_item()?),
            _ => return Err(self.error(span, Expected::Word("'@attach' or '@export'"))),
        }
        Ok(())
    }

    fn attach_item(&mut self) -> Result<Attach, Error> {
        let name = self.ident(Expected::Word("attach name"))?;
        self.expect_keyword("from")?;
        let path = self.string(Expected::Word("attach path"))?;
        self.expect_punct(Punct::Semicolon, Punct::Semicolon)?;
        Ok(Attach { name, path })
    }

    fn export_item(&mut self) -> Result<Export, Error> {
        let path = self.string(Expected::Word("export path"))?;
        self.expect_punct(Punct::Semicolon, Punct::Semicolon)?;
        Ok(Export { path })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_service_kind_round_trips_through_its_name() {
        let name: &'static str = ServiceKind::Palette.into();
        assert_eq!(name, "palette");
        assert_eq!(name.parse(), Ok(ServiceKind::Palette));
    }
}
