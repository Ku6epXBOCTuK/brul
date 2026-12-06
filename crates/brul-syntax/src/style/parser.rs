use brul_style::validate::{self, PropertyAt, RuleAt, ThemeAt, ThemeKeyAt};
use brul_style::{
    Animation, ClassRule, Kind, Property, State, Stylesheet, Theme, ThemeEntry, Type,
};

use crate::ast::Expr;
use crate::cursor::Cursor;
use crate::error::Error;
use crate::markup::EventName;
use crate::script;
use crate::style::shorthand;
use crate::style::value;

#[derive(Debug)]
pub struct Style {
    pub stylesheet: Stylesheet,
    pub overrides: Vec<Override>,
    pub effects: Vec<EffectRule>,
    pub bindings: Vec<Binding>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Element(String),
    Event(EventName),
}

#[derive(Debug, Clone)]
pub struct Binding {
    pub target: Target,
    pub class: String,
    pub at: usize,
}

#[derive(Debug, Clone)]
pub struct EffectRule {
    pub class: String,
    pub name: String,
    pub args: Vec<Expr>,
    pub at: usize,
}

#[derive(Debug)]
pub struct Override {
    pub component: String,
    pub component_at: usize,
    pub rules: Vec<ClassRule>,
    pub positions: Vec<RuleAt>,
}

pub fn parse_file(source: &str) -> Result<Stylesheet, Error> {
    Ok(parse(source, Scope::Standalone)?.stylesheet)
}

pub fn parse_file_in(source: &str, palette: &[Theme]) -> Result<Stylesheet, Error> {
    Ok(parse(source, Scope::Imported(palette))?.stylesheet)
}

pub fn parse_file_in_with_effects(
    source: &str,
    palette: &[Theme],
) -> Result<(Stylesheet, Vec<EffectRule>), Error> {
    let style = parse(source, Scope::Imported(palette))?;
    Ok((style.stylesheet, style.effects))
}

pub fn parse_root(source: &str) -> Result<Style, Error> {
    parse(
        source,
        Scope::Root {
            palette: None,
            require_source: true,
        },
    )
}

pub fn parse_root_with_palette(source: &str, palette: &[Theme]) -> Result<Style, Error> {
    parse(
        source,
        Scope::Root {
            palette: Some(palette),
            require_source: true,
        },
    )
}

pub fn parse_component(source: &str) -> Result<Style, Error> {
    parse(
        source,
        Scope::Root {
            palette: None,
            require_source: false,
        },
    )
}

#[derive(Clone, Copy)]
pub(super) enum Scope<'a> {
    Root {
        palette: Option<&'a [Theme]>,
        require_source: bool,
    },
    Standalone,
    Imported(&'a [Theme]),
    Builtin(&'a [Theme]),
}

impl<'a> Scope<'a> {
    fn palette(self) -> Option<&'a [Theme]> {
        match self {
            Self::Root { palette, .. } => palette,
            Self::Imported(palette) | Self::Builtin(palette) => Some(palette),
            Self::Standalone => None,
        }
    }

    fn require_source(self) -> bool {
        matches!(
            self,
            Self::Root {
                require_source: true,
                ..
            }
        )
    }

    fn allows_overrides(self) -> bool {
        matches!(self, Self::Root { .. })
    }

    fn allows_bindings(self) -> bool {
        matches!(self, Self::Builtin(_))
    }
}

pub(super) fn parse(source: &str, scope: Scope<'_>) -> Result<Style, Error> {
    let mut cursor = Cursor::new(source);
    let mut themes = Vec::new();
    let mut theme_positions = Vec::new();
    let mut rules = Vec::new();
    let mut positions = Vec::new();
    let mut overrides = Vec::new();
    let mut effects = Vec::new();
    let mut bindings = Vec::new();
    loop {
        cursor.skip_trivia();
        if cursor.peek().is_none() {
            break;
        }
        if cursor.peek() == Some('@') {
            if !scope.allows_bindings() {
                return Err(cursor.error(Error::custom(
                    "bindings are only allowed in the builtin stylesheet",
                )));
            }
            let binding = binding(&mut cursor)?;
            if bindings
                .iter()
                .any(|other: &Binding| other.target == binding.target)
            {
                // NOTE: duplicate targets would make the applied class order-dependent
                return Err(Error::at(
                    source,
                    binding.at,
                    Error::custom(format!("duplicate binding for '{:?}'", binding.target)),
                ));
            }
            bindings.push(binding);
        } else if cursor.eat_keyword("theme") {
            if scope.palette().is_some() {
                let error = if matches!(
                    scope,
                    Scope::Root {
                        palette: Some(_),
                        ..
                    }
                ) {
                    Error::ThemeFromService
                } else {
                    Error::ThemeNotRoot
                };
                return Err(cursor.error(error));
            }
            let (theme, position) = cursor.theme()?;
            themes.push(theme);
            theme_positions.push(position);
        } else if cursor.eat_keyword("override") {
            if !scope.allows_overrides() {
                return Err(cursor.error(Error::OverrideNotRoot));
            }
            let (over, over_effects) = cursor.override_block()?;
            if let Some(effect) = over_effects.first() {
                return Err(Error::at(
                    source,
                    effect.at,
                    Error::custom("effect is not allowed inside an override"),
                ));
            }
            overrides.push(over);
        } else {
            let (rule, position, rule_effects) = cursor.class_rule()?;
            if !scope.allows_bindings() && rule.class.starts_with("brul-") {
                return Err(Error::at(
                    source,
                    position.class_at,
                    Error::custom(format!("class name '{}' is reserved", rule.class)),
                ));
            }
            rules.push(rule);
            positions.push(position);
            effects.extend(rule_effects);
        }
    }
    let report = |error: brul_style::ValidationError| {
        Error::at(source, error.at, Error::custom(error.message))
    };
    let declared = match scope.palette() {
        Some(palette) => palette,
        None => {
            validate::themes(&themes, &theme_positions).map_err(report)?;
            &themes
        }
    };
    let require_source = scope.require_source();
    validate::refs(declared, &rules, &positions, require_source).map_err(report)?;
    for over in &overrides {
        validate::refs(declared, &over.rules, &over.positions, require_source).map_err(report)?;
    }
    validate::states(&rules, &positions).map_err(report)?;
    for binding in &bindings {
        if !rules
            .iter()
            .any(|rule: &brul_style::ClassRule| rule.class == binding.class)
        {
            return Err(Error::at(
                source,
                binding.at,
                Error::custom(format!(
                    "binding references unknown class '{}'",
                    binding.class
                )),
            ));
        }
    }
    Ok(Style {
        stylesheet: Stylesheet {
            themes: declared.to_vec(),
            rules,
        },
        overrides,
        effects,
        bindings,
    })
}

fn binding(cursor: &mut Cursor<'_>) -> Result<Binding, Error> {
    let at = cursor.pos();
    cursor.expect('@')?;
    let name = cursor.ident()?;
    if name != "apply" {
        return Err(cursor.error_at(at, Error::UnexpectedDirective(name)));
    }
    let target = if cursor.eat_keyword("on") {
        Target::Event(EventName::from(cursor.ident()?.as_str()))
    } else {
        Target::Element(cursor.ident()?)
    };
    let class = cursor.ident()?;
    cursor.expect(';')?;
    Ok(Binding { target, class, at })
}

fn arguments_end(source: &str, start: usize) -> Result<usize, Error> {
    let bytes = source.as_bytes();
    let mut depth = 1usize;
    let mut quote = None;
    let mut at = start;
    while at < bytes.len() {
        match quote {
            Some(ch) => {
                if bytes[at] == b'\\' {
                    at += 2;
                    continue;
                }
                if bytes[at] == ch {
                    quote = None;
                }
            }
            None => match bytes[at] {
                b'"' | b'\'' | b'`' => quote = Some(bytes[at]),
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(at);
                    }
                }
                _ => {}
            },
        }
        at += 1;
    }
    Err(Error::at(
        source,
        start,
        Error::custom("unclosed effect arguments"),
    ))
}

fn padded_arguments(source: &str, start: usize, end: usize) -> String {
    let prefix = &source[..start];
    let lines = prefix.bytes().filter(|byte| *byte == b'\n').count();
    let column = prefix.rsplit('\n').next().unwrap_or("").len();
    let mut padded = "\n".repeat(lines);
    padded.push_str(&" ".repeat(column));
    padded.push_str(&source[start..end]);
    padded
}

impl Cursor<'_> {
    fn class_rule(&mut self) -> Result<(ClassRule, RuleAt, Vec<EffectRule>), Error> {
        self.expect('.')?;
        let class_at = self.value_start();
        let class = self.ident()?;
        let state = self.state()?;
        let mut properties = Vec::new();
        let mut positions = Vec::new();
        let mut animations = Vec::new();
        let mut animation_positions = Vec::new();
        let mut effects = Vec::new();
        self.braced_items(|cursor| {
            let at = cursor.value_start();
            if cursor.eat_keyword("effect") {
                if state.is_some() {
                    return Err(Error::at(
                        cursor.source(),
                        at,
                        Error::custom("effect is not allowed in a state rule"),
                    ));
                }
                cursor.expect(':')?;
                let name = cursor.ident()?;
                cursor.expect('(')?;
                let start = cursor.pos();
                let end = arguments_end(cursor.source(), start)?;
                let inner = padded_arguments(cursor.source(), start, end);
                let (args, _) = script::expression_list_in(&inner)?;
                cursor.set_pos(end + 1);
                cursor.expect(';')?;
                effects.push(EffectRule {
                    class: class.clone(),
                    name,
                    args,
                    at,
                });
            } else if cursor.eat_keyword("animate") {
                animations.push(cursor.animation()?);
                animation_positions.push(PropertyAt { at });
            } else {
                for (property, at) in cursor.property()? {
                    properties.push(property);
                    positions.push(at);
                }
            }
            Ok(())
        })?;
        Ok((
            ClassRule {
                class,
                state,
                properties,
                animations,
            },
            RuleAt {
                class_at,
                properties: positions,
                animations: animation_positions,
            },
            effects,
        ))
    }

    fn override_block(&mut self) -> Result<(Override, Vec<EffectRule>), Error> {
        let component_at = self.value_start();
        let component = self.ident()?;
        let mut rules = Vec::new();
        let mut positions = Vec::new();
        let mut effects = Vec::new();
        self.braced_items(|cursor| {
            let (rule, position, rule_effects) = cursor.class_rule()?;
            rules.push(rule);
            positions.push(position);
            effects.extend(rule_effects);
            Ok(())
        })?;
        Ok((
            Override {
                component,
                component_at,
                rules,
                positions,
            },
            effects,
        ))
    }

    fn animation(&mut self) -> Result<Animation, Error> {
        let at = self.value_start();
        let name = self.ident()?;
        let property = Kind::from_name(&name)
            .ok_or_else(|| Error::at(self.source(), at, Error::UnknownProperty(name.clone())))?;
        if !property.animatable() {
            return Err(Error::at(
                self.source(),
                at,
                Error::NotAnimatable(name.clone()),
            ));
        }
        self.expect(':')?;
        let duration = value::duration(&mut *self, &name)?;
        self.expect(';')?;
        Ok(Animation { property, duration })
    }

    fn state(&mut self) -> Result<Option<State>, Error> {
        if !self.eat(':') {
            return Ok(None);
        }
        let at = self.value_start();
        let name = self.ident()?;
        let state = name
            .parse::<State>()
            .map_err(|_| Error::at(self.source(), at, Error::UnknownState))?;
        Ok(Some(state))
    }

    fn theme(&mut self) -> Result<(Theme, ThemeAt), Error> {
        let name_at = self.value_start();
        let name = self.ident()?;
        let mut properties = Vec::new();
        let mut positions = Vec::new();
        self.braced_items(|cursor| {
            let (property, at) = cursor.theme_property()?;
            properties.push(property);
            positions.push(at);
            Ok(())
        })?;
        Ok((
            Theme { name, properties },
            ThemeAt {
                name_at,
                properties: positions,
            },
        ))
    }

    fn property(&mut self) -> Result<Vec<(Property, PropertyAt)>, Error> {
        let at = self.value_start();
        let name = self.ident()?;
        if let Some(shorthand) = shorthand::get(&name) {
            self.expect(':')?;
            let values = (shorthand.parse)(&mut *self, &name)?;
            self.expect(';')?;
            return Ok(shorthand
                .properties(values)
                .into_iter()
                .map(|property| (property, PropertyAt { at }))
                .collect());
        }
        let kind = Kind::from_name(&name)
            .ok_or_else(|| Error::at(self.source(), at, Error::UnknownProperty(name.clone())))?;
        let spec = kind.spec();
        self.expect(':')?;
        let value = value::value(&mut *self, spec.theme_type().is_some(), spec.ty, &name)?;
        self.expect(';')?;
        Ok(vec![(Property { kind, value }, PropertyAt { at })])
    }

    fn theme_property(&mut self) -> Result<(ThemeEntry, ThemeKeyAt), Error> {
        let at = self.value_start();
        let key = self.ident()?;
        self.expect(':')?;
        let value = value::value(&mut *self, false, Type::ThemeKey, &key)?;
        self.expect(';')?;
        Ok((
            ThemeEntry {
                key: key.clone(),
                value,
            },
            ThemeKeyAt { key, at },
        ))
    }
}
