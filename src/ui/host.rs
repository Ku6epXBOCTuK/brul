use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use brul_window::{WindowCommand, WindowKey};

use crate::{Error, Host, Theme, Value};

#[derive(Clone, Copy)]
pub(crate) enum ThemeSelection<T: Theme> {
    System(Option<T>),
    Fixed(T),
}

impl<T: Theme> ThemeSelection<T> {
    pub(crate) fn new(fixed: Option<T>) -> Self {
        match fixed {
            Some(theme) => Self::Fixed(theme),
            None => Self::System(None),
        }
    }

    pub(crate) fn applied(self) -> Option<T> {
        match self {
            Self::System(theme) => theme,
            Self::Fixed(theme) => Some(theme),
        }
    }

    pub(crate) fn resolve(self, system: Option<T>) -> Option<T> {
        match self {
            Self::System(previous) => system.or(previous),
            Self::Fixed(theme) => Some(theme),
        }
    }
}

#[derive(Clone)]
pub(crate) struct ThemeChannel<T: Theme> {
    inner: Rc<RefCell<ThemeChannelInner<T>>>,
}

struct ThemeChannelInner<T: Theme> {
    selection: ThemeSelection<T>,
    requests: Vec<T>,
}

impl<T: Theme> ThemeChannel<T> {
    pub(crate) fn new(fixed: Option<T>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(ThemeChannelInner {
                selection: ThemeSelection::new(fixed),
                requests: Vec::new(),
            })),
        }
    }

    pub(crate) fn request(&self, theme: T) {
        self.inner.borrow_mut().requests.push(theme);
    }

    pub(crate) fn pending(&self) -> Option<T> {
        self.inner.borrow().requests.last().copied()
    }

    pub(crate) fn drain_requests(&self) -> Vec<T> {
        std::mem::take(&mut self.inner.borrow_mut().requests)
    }

    pub(crate) fn selection(&self) -> ThemeSelection<T> {
        self.inner.borrow().selection
    }

    pub(crate) fn follows_system(&self) -> bool {
        matches!(self.inner.borrow().selection, ThemeSelection::System(_))
    }

    pub(crate) fn system(&self) -> Option<T> {
        match self.inner.borrow().selection {
            ThemeSelection::System(theme) => theme,
            ThemeSelection::Fixed(_) => None,
        }
    }

    pub(crate) fn name(&self) -> Option<&'static str> {
        self.pending()
            .or_else(|| self.selection().applied())
            .map(T::name)
    }

    pub(crate) fn apply(&self, theme: T) {
        self.inner.borrow_mut().selection = ThemeSelection::Fixed(theme);
    }

    pub(crate) fn set_system(&self, theme: Option<T>) {
        self.inner.borrow_mut().selection = ThemeSelection::System(theme);
    }
}

pub(crate) struct CommandHost<T: Theme> {
    pub(crate) commands: Rc<RefCell<Vec<WindowCommand>>>,
    pub(crate) app: Option<Box<dyn Host>>,
    pub(crate) windows: Rc<HashMap<String, WindowKey>>,
    pub(crate) theme: ThemeChannel<T>,
}

impl<T: Theme> Host for CommandHost<T> {
    fn call(&mut self, name: &str, arguments: &[Value]) -> Result<Value, Error> {
        tracing::debug!(name, arguments = arguments.len(), "host call");
        if let Some(result) = self.framework_call(name, arguments) {
            return result;
        }
        self.delegate(name, arguments)
    }

    fn commands(&self) -> Vec<&'static str> {
        match &self.app {
            Some(app) => app.commands(),
            None => Vec::new(),
        }
    }
}

impl<T: Theme> CommandHost<T> {
    pub(crate) fn theme_name(&self) -> Option<&'static str> {
        self.theme.name()
    }

    pub(crate) fn request_theme(&self, name: String) -> Result<(), Error> {
        let theme = T::parse(&name).ok_or(Error::UnknownTheme(name))?;
        self.theme.request(theme);
        Ok(())
    }

    fn delegate(&mut self, name: &str, arguments: &[Value]) -> Result<Value, Error> {
        match &mut self.app {
            Some(host) => host.call(name, arguments),
            None => Err(Error::UnknownFunction(name.to_owned())),
        }
    }
}

fn no_arguments(arguments: &[Value], name: &str) -> Result<(), Error> {
    if arguments.is_empty() {
        Ok(())
    } else {
        Err(Error::arity(name, 0))
    }
}

fn one_argument<T>(arguments: &[Value], name: &'static str) -> Result<T, Error>
where
    T: for<'a> TryFrom<&'a Value, Error = Error>,
{
    let [value] = arguments else {
        return Err(Error::arity(name, 1));
    };
    T::try_from(value).map_err(|error| error.at_command(name))
}

include!(concat!(env!("OUT_DIR"), "/lang_builtin_host.rs"));
