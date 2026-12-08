use std::hash::{Hash, Hasher};
use std::sync::Arc;

use brul_ident::TimerId;
use brul_syntax::TypeName;

use crate::{Error, Items, Object};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    String(Arc<str>),
    Bool(bool),
    Null,
    Array(Arc<Vec<Value>>),
    Object(Object),
    Image(Arc<str>),
    ImageBytes(Arc<[u8]>),
    Timer(TimerId),
}

impl Hash for Value {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            Value::Number(number) => number.to_bits().hash(state),
            Value::String(text) => text.as_ref().hash(state),
            Value::Bool(flag) => flag.hash(state),
            Value::Null => {}
            Value::Array(items) => items.hash(state),
            Value::Object(entries) => entries.hash(state),
            Value::Image(path) => path.as_ref().hash(state),
            Value::ImageBytes(bytes) => bytes.as_ref().hash(state),
            Value::Timer(id) => id.hash(state),
        }
    }
}

impl TypeName for Value {
    fn type_name(&self) -> &'static str {
        match self {
            Value::Number(_) => "Number",
            Value::String(_) => "String",
            Value::Bool(_) => "Bool",
            Value::Null => "Null",
            Value::Array(_) => "Array",
            Value::Object(_) => "Object",
            Value::Image(_) | Value::ImageBytes(_) => "Image",
            Value::Timer(_) => "Timer",
        }
    }
}

impl Value {
    pub fn image_bytes(bytes: &[u8]) -> Self {
        Self::ImageBytes(Arc::from(bytes))
    }

    fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(number) => Some(*number),
            _ => None,
        }
    }

    pub fn as_image(&self) -> Option<&str> {
        match self {
            Value::Image(path) => Some(path.as_ref()),
            _ => None,
        }
    }

    pub fn as_timer(&self) -> Option<TimerId> {
        match self {
            Value::Timer(id) => Some(*id),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::String(content) => Some(content.as_ref()),
            _ => None,
        }
    }

    pub fn as_flag(&self) -> Option<bool> {
        match self {
            Value::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_pixels(&self) -> Option<i32> {
        let number = self.as_number()?;
        if !number.is_finite() {
            return None;
        }
        let pixels = number.round();
        (pixels >= f64::from(i32::MIN) && pixels <= f64::from(i32::MAX)).then_some(pixels as i32)
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::String(Arc::from(text))
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self::String(Arc::from(text))
    }
}

impl From<f64> for Value {
    fn from(number: f64) -> Self {
        Self::Number(number)
    }
}

pub fn items(value: &Value) -> Items {
    match value {
        Value::Array(items) => items.iter().cloned().map(crate::Dyn::from).collect(),
        Value::Object(object) => object.values().cloned().map(crate::Dyn::from).collect(),
        _ => Vec::new(),
    }
}

impl From<Vec<Value>> for Value {
    fn from(items: Vec<Value>) -> Self {
        Self::Array(items.into())
    }
}

impl From<bool> for Value {
    fn from(flag: bool) -> Self {
        Self::Bool(flag)
    }
}

impl From<TimerId> for Value {
    fn from(id: TimerId) -> Self {
        Self::Timer(id)
    }
}

impl<'a> TryFrom<&'a Value> for &'a str {
    type Error = Error;

    fn try_from(value: &'a Value) -> Result<Self, Self::Error> {
        value
            .as_text()
            .ok_or_else(|| Error::conversion("String", value))
    }
}

impl TryFrom<&Value> for String {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        value
            .as_text()
            .map(str::to_owned)
            .ok_or_else(|| Error::conversion("String", value))
    }
}

impl TryFrom<&Value> for f64 {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        value
            .as_number()
            .ok_or_else(|| Error::conversion("Number", value))
    }
}

impl TryFrom<&Value> for bool {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        value
            .as_flag()
            .ok_or_else(|| Error::conversion("Bool", value))
    }
}

impl TryFrom<&Value> for TimerId {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        value
            .as_timer()
            .ok_or_else(|| Error::conversion("Timer", value))
    }
}

impl TryFrom<&Value> for () {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        match value {
            Value::Null => Ok(()),
            other => Err(Error::conversion("Null", other)),
        }
    }
}

impl TryFrom<&Value> for usize {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        match value.as_number() {
            Some(number) if number.fract() == 0.0 && number >= 0.0 => Ok(number as Self),
            _ => Err(Error::conversion("a non-negative integer", value)),
        }
    }
}

pub fn command_argument<'a, T>(value: &'a Value, command: &'static str) -> Result<T, Error>
where
    T: TryFrom<&'a Value, Error = Error>,
{
    T::try_from(value).map_err(|error| error.at_command(command))
}

fn integer(number: f64, expected: &'static str, minimum: f64, maximum: f64) -> Result<f64, Error> {
    if number.fract() == 0.0 && number >= minimum && number < maximum {
        Ok(number)
    } else {
        Err(Error::conversion(expected, &Value::Number(number)))
    }
}

impl TryFrom<&Value> for i32 {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        let number = value
            .as_number()
            .ok_or_else(|| Error::conversion("Number", value))?;
        Ok(integer(number, "a 32-bit integer", -2147483648.0, 2147483648.0)? as Self)
    }
}

impl TryFrom<&Value> for i64 {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        let number = value
            .as_number()
            .ok_or_else(|| Error::conversion("Number", value))?;
        Ok(integer(
            number,
            "a 64-bit integer",
            -9223372036854775808.0,
            9223372036854775808.0,
        )? as Self)
    }
}

impl TryFrom<&Value> for u32 {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        let number = value
            .as_number()
            .ok_or_else(|| Error::conversion("Number", value))?;
        Ok(integer(number, "an unsigned 32-bit integer", 0.0, 4294967296.0)? as Self)
    }
}

impl TryFrom<&Value> for u64 {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        let number = value
            .as_number()
            .ok_or_else(|| Error::conversion("Number", value))?;
        Ok(integer(
            number,
            "an unsigned 64-bit integer",
            0.0,
            18446744073709551616.0,
        )? as Self)
    }
}

impl TryFrom<&Value> for Value {
    type Error = Error;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        Ok(value.clone())
    }
}

pub struct Fields<'a> {
    object: &'a Object,
}

impl<'a> Fields<'a> {
    pub fn new(value: &'a Value) -> Result<Self, Error> {
        match value {
            Value::Object(object) => Ok(Self { object }),
            other => Err(Error::conversion("Object", other)),
        }
    }

    pub fn take<T: TryFrom<&'a Value, Error = Error>>(&mut self, name: &str) -> Result<T, Error> {
        let value = self
            .object
            .get(name)
            .ok_or_else(|| Error::MissingField(name.to_owned()))?;
        T::try_from(value)
    }
}

#[cfg(test)]
mod tests {
    use std::hash::DefaultHasher;

    use super::*;

    #[test]
    fn as_pixels_rounds_to_the_nearest_pixel() {
        for value in [0.0, -3.0, 4.0, f64::from(i32::MIN), f64::from(i32::MAX)] {
            assert_eq!(Value::Number(value).as_pixels(), Some(value as i32));
        }
        for (value, pixels) in [
            (1.5, 2),
            (-1.5, -2),
            (2.4999, 2),
            (0.1 + 0.2, 0),
            (99.9999999, 100),
        ] {
            assert_eq!(Value::Number(value).as_pixels(), Some(pixels), "{value}");
        }
        for value in [
            f64::NAN,
            f64::INFINITY,
            f64::from(i32::MIN) - 1.0,
            f64::from(i32::MAX) + 1.0,
        ] {
            assert_eq!(Value::Number(value).as_pixels(), None, "{value}");
        }
    }

    #[test]
    fn a_scalar_becomes_a_value() {
        assert_eq!(Value::from("a"), Value::String("a".into()));
        assert_eq!(Value::from("a".to_owned()), Value::String("a".into()));
        assert_eq!(Value::from(1.5), Value::Number(1.5));
        assert_eq!(Value::from(true), Value::Bool(true));
    }

    #[test]
    fn only_the_matching_variant_converts() {
        assert_eq!(Value::String("a".into()).as_text(), Some("a"));
        assert_eq!(Value::Bool(true).as_flag(), Some(true));
        assert_eq!(Value::Number(1.0).as_pixels(), Some(1));
        assert_eq!(Value::Image("a.png".into()).as_image(), Some("a.png"));
        for value in [
            Value::Null,
            Value::Number(1.0),
            Value::Array(Vec::new().into()),
            Value::Object(Object::default()),
            Value::Image("a.png".into()),
        ] {
            assert_eq!(value.as_text(), None, "{value:?}");
            assert_eq!(value.as_flag(), None, "{value:?}");
        }
        for value in [
            Value::Null,
            Value::String("1".into()),
            Value::Bool(true),
            Value::Array(Vec::new().into()),
            Value::Object(Object::default()),
            Value::Image("a.png".into()),
        ] {
            assert_eq!(value.as_pixels(), None, "{value:?}");
        }
    }

    #[test]
    fn try_from_uses_the_same_conversions_as_the_accessors() {
        let text = Value::String("a".into());
        assert_eq!(<&str>::try_from(&text), Ok("a"));
        assert_eq!(String::try_from(&text), Ok("a".to_owned()));

        let flag = Value::Bool(true);
        assert_eq!(bool::try_from(&flag), Ok(true));

        let number = Value::Number(2.0);
        assert_eq!(f64::try_from(&number), Ok(2.0));
        assert_eq!(usize::try_from(&number), Ok(2));
        assert_eq!(number.as_pixels(), Some(2));

        for value in [Value::Null, Value::Number(1.5), Value::Bool(true)] {
            assert!(<&str>::try_from(&value).is_err(), "{value:?}");
        }
        for value in [Value::Null, Value::String("1".into()), Value::Number(1.5)] {
            assert!(bool::try_from(&value).is_err(), "{value:?}");
        }
        assert!(usize::try_from(&Value::Number(-1.0)).is_err());
        assert!(usize::try_from(&Value::Number(1.5)).is_err());
    }

    #[test]
    fn hashing_covers_the_variant_and_the_whole_shape() {
        let fingerprint = |value: &Value| {
            let mut hasher = DefaultHasher::new();
            value.hash(&mut hasher);
            hasher.finish()
        };

        assert_eq!(
            fingerprint(&Value::Number(1.0)),
            fingerprint(&Value::Number(1.0))
        );
        assert_ne!(
            fingerprint(&Value::Number(1.0)),
            fingerprint(&Value::String("1".into()))
        );
        assert_ne!(
            fingerprint(&Value::Array(vec![Value::Number(1.0)].into())),
            fingerprint(&Value::Array(vec![Value::String("1".into())].into()))
        );
        assert_ne!(
            fingerprint(&Value::Object(
                Object::builder().field("a", Value::Null).into()
            )),
            fingerprint(&Value::Object(
                Object::builder().field("b", Value::Null).into()
            ))
        );
    }

    #[test]
    fn every_integer_kind_converts_with_a_range_check() {
        let number = Value::Number(3.0);
        assert_eq!(i32::try_from(&number), Ok(3));
        assert_eq!(i64::try_from(&number), Ok(3));
        assert_eq!(u32::try_from(&number), Ok(3));
        assert_eq!(u64::try_from(&number), Ok(3));
        assert_eq!(Value::try_from(&number), Ok(number.clone()));

        for bad in [-1.0, 3.5, f64::INFINITY] {
            let value = Value::Number(bad);
            assert!(u32::try_from(&value).is_err(), "{bad}");
        }
        for bad in [3.5, f64::INFINITY] {
            let value = Value::Number(bad);
            assert!(i32::try_from(&value).is_err(), "{bad}");
        }
        assert_eq!(i32::try_from(&Value::Number(-1.0)), Ok(-1));
        assert!(u32::try_from(&Value::Number(4294967296.0)).is_err());
    }

    #[test]
    fn a_command_argument_names_the_command_on_conversion_error() {
        let value = Value::from("wrong");
        assert_eq!(
            command_argument::<i32>(&value, "act"),
            Err(Error::Argument {
                name: "act",
                expected: "Number",
                found: "String",
            })
        );
        assert_eq!(command_argument::<i32>(&Value::Number(4.0), "act"), Ok(4));
    }
}
