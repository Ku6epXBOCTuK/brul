mod ast;
mod parser;
mod rule;

pub use brul_widget_schema::{Body, Widget};

pub use ast::{
    AnchorName, Arg, Block, BlockItem, Branch, Declaration, DeclarationKind, EachBlock, Element,
    Event, EventParam, File, IfBlock, Member, Prop, PropType, Slot, StructureRef,
};
pub use parser::parse_file;
pub use rule::Rule;
