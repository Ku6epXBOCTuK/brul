use std::fmt;

use brul_widget_schema::Event as CatalogEvent;

use crate::ast::{Expr, Position};

pub use crate::types::Type as PropType;

use super::Widget;

#[derive(Debug, Clone, PartialEq)]
pub struct File {
    pub declaration: Option<Declaration>,
}

#[derive(Debug, Clone)]
pub struct Declaration {
    pub name: String,
    pub members: Vec<Member>,
    pub position: Position,
    pub kind: DeclarationKind,
}

impl PartialEq for Declaration {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.members == other.members && self.kind == other.kind
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DeclarationKind {
    Component,
    Window { args: Vec<Arg> },
}

impl Declaration {
    pub fn is_window(&self) -> bool {
        matches!(self.kind, DeclarationKind::Window { .. })
    }

    pub fn args(&self) -> &[Arg] {
        match &self.kind {
            DeclarationKind::Window { args } => args,
            DeclarationKind::Component => &[],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Member {
    Prop(Prop),
    Event(Event),
    Element(Element),
    Slot(Slot),
    If(IfBlock),
    Each(EachBlock),
}

impl Member {
    pub fn structure(&self) -> Option<StructureRef<'_>> {
        match self {
            Member::Element(element) => Some(StructureRef::Element(element)),
            Member::Slot(slot) => Some(StructureRef::Slot(slot)),
            Member::If(block) => Some(StructureRef::If(block)),
            Member::Each(block) => Some(StructureRef::Each(block)),
            Member::Prop(_) | Member::Event(_) => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Element {
    pub name: String,
    pub widget: Option<Widget>,
    pub args: Vec<Arg>,
    pub block: Block,
    pub position: Position,
}

impl PartialEq for Element {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.widget == other.widget
            && self.args == other.args
            && self.block == other.block
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub items: Vec<BlockItem>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BlockItem {
    Element(Element),
    If(IfBlock),
    Each(EachBlock),
    Slot(Slot),
    Expr(Expr),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StructureRef<'a> {
    Element(&'a Element),
    Slot(&'a Slot),
    If(&'a IfBlock),
    Each(&'a EachBlock),
}

impl From<StructureRef<'_>> for BlockItem {
    fn from(item: StructureRef<'_>) -> Self {
        match item {
            StructureRef::Element(element) => Self::Element(element.clone()),
            StructureRef::Slot(slot) => Self::Slot(slot.clone()),
            StructureRef::If(block) => Self::If(block.clone()),
            StructureRef::Each(block) => Self::Each(block.clone()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub name: Option<String>,
    pub block: Option<Block>,
    pub position: Position,
}

#[derive(Debug, Clone)]
pub struct IfBlock {
    pub branches: Vec<Branch>,
    pub else_block: Option<Block>,
    pub position: Position,
}

impl PartialEq for IfBlock {
    fn eq(&self, other: &Self) -> bool {
        self.branches == other.branches && self.else_block == other.else_block
    }
}

#[derive(Debug, Clone)]
pub struct Branch {
    pub condition: Expr,
    pub block: Block,
    pub position: Position,
}

impl PartialEq for Branch {
    fn eq(&self, other: &Self) -> bool {
        self.condition == other.condition && self.block == other.block
    }
}

#[derive(Debug, Clone)]
pub struct EachBlock {
    pub collection: Expr,
    pub item: String,
    pub index: Option<String>,
    pub key: Option<Expr>,
    pub block: Block,
    pub else_block: Option<Block>,
    pub position: Position,
}

impl PartialEq for EachBlock {
    fn eq(&self, other: &Self) -> bool {
        self.collection == other.collection
            && self.item == other.item
            && self.index == other.index
            && self.key == other.key
            && self.block == other.block
            && self.else_block == other.else_block
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Prop {
    pub name: String,
    pub ty: PropType,
    pub default: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub name: String,
    pub params: Vec<EventParam>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventParam {
    pub name: String,
    pub ty: PropType,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnchorName {
    pub name: String,
    pub position: Position,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EventName {
    Builtin(CatalogEvent),
    Close,
    Custom(String),
}

impl EventName {
    pub fn name(&self) -> &str {
        match self {
            Self::Builtin(event) => event.name(),
            Self::Close => "close",
            Self::Custom(name) => name,
        }
    }
}

impl From<&str> for EventName {
    fn from(value: &str) -> Self {
        match CatalogEvent::from_name(value) {
            Some(event) => Self::Builtin(event),
            None if value == "close" => Self::Close,
            None => Self::Custom(value.to_owned()),
        }
    }
}

impl From<String> for EventName {
    fn from(value: String) -> Self {
        Self::from(value.as_str())
    }
}

impl fmt::Display for EventName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HandlerName {
    DragWindow,
    Custom(String),
}

impl HandlerName {
    pub fn name(&self) -> &str {
        match self {
            Self::DragWindow => "dragWindow",
            Self::Custom(name) => name,
        }
    }
}

impl From<&str> for HandlerName {
    fn from(value: &str) -> Self {
        match value {
            "dragWindow" => Self::DragWindow,
            _ => Self::Custom(value.to_owned()),
        }
    }
}

impl From<String> for HandlerName {
    fn from(value: String) -> Self {
        Self::from(value.as_str())
    }
}

impl fmt::Display for HandlerName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Class(String),
    Name(AnchorName),
    Named {
        name: String,
        value: Expr,
    },
    Handler {
        event: EventName,
        handler: HandlerName,
    },
    Anchor(AnchorName),
    Attach {
        name: String,
        params: Vec<(String, Expr)>,
        position: Position,
    },
}
