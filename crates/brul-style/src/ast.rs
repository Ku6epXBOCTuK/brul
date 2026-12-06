use crate::grid::{AreaTemplate, GridLine, TrackSize};
use crate::properties::Kind;

#[derive(Debug, Clone, PartialEq)]
pub struct Stylesheet {
    pub themes: Vec<Theme>,
    pub rules: Vec<ClassRule>,
}

impl Stylesheet {
    pub fn has_theme(&self, name: &str) -> bool {
        self.themes.iter().any(|theme| theme.name == name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub name: String,
    pub properties: Vec<ThemeEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThemeEntry {
    pub key: String,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClassRule {
    pub class: String,
    pub state: Option<State>,
    pub properties: Vec<Property>,
    pub animations: Vec<Animation>,
}

macro_rules! define_states {
    ($(($syntax:ident, $gui:ident, $field:ident, $keyword:literal)),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum State {
            $($syntax),+
        }

        impl ::std::fmt::Display for State {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                match *self {
                    $(State::$syntax => f.write_str($keyword)),+
                }
            }
        }

        impl ::std::str::FromStr for State {
            type Err = ();

            fn from_str(name: &str) -> Result<Self, Self::Err> {
                $(
                    if name == $keyword {
                        return Ok(State::$syntax);
                    }
                )+
                Err(())
            }
        }

        impl State {
            pub const ALL: &'static [State] = &[$(State::$syntax),+];
        }
    };
}

crate::states!(define_states);

#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub kind: Kind,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Animation {
    pub property: Kind,
    pub duration: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Px(f64),
    Percent(f64),
    String(String),
    Keyword(String),
    Color(Color),
    ThemeRef(String),
    ColorExpr(ColorExpr),
    Gradient(Gradient),
    Bool(bool),
    TrackList(Vec<TrackSize>),
    GridLine(GridLine),
    AreaTemplate(AreaTemplate),
    GridArea(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    pub angle: f64,
    pub from: ColorValue,
    pub to: ColorValue,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ColorValue {
    Color(Color),
    Theme(String),
    Expr(Box<ColorExpr>),
}

impl ColorValue {
    pub fn keys<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Self::Color(_) => {}
            Self::Theme(key) => out.push(key),
            Self::Expr(expr) => expr.keys(out),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ColorExpr {
    Alpha {
        color: ColorValue,
        amount: f64,
    },
    Mix {
        from: ColorValue,
        to: ColorValue,
        amount: f64,
    },
    Lighten {
        color: ColorValue,
        amount: f64,
    },
    Darken {
        color: ColorValue,
        amount: f64,
    },
}

impl ColorExpr {
    pub fn keys<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Self::Alpha { color, .. }
            | Self::Lighten { color, .. }
            | Self::Darken { color, .. } => color.keys(out),
            Self::Mix { from, to, .. } => {
                from.keys(out);
                to.keys(out);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Color = Color {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };

    pub const WHITE: Color = Color {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };

    pub fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color { r, g, b, a: 255 }
    }

    pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
        Color { r, g, b, a }
    }
}

#[cfg(test)]
mod tests {
    use super::State;

    #[test]
    fn every_state_has_its_own_name() {
        let mut names: Vec<String> = State::ALL.iter().map(ToString::to_string).collect();
        assert!(names.iter().all(|name| !name.is_empty()));
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), State::ALL.len());
        for &state in State::ALL {
            assert_eq!(state.to_string().parse::<State>(), Ok(state));
        }
    }
}
