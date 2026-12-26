use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use brul_window::{WindowCommand, WindowKey};

use crate::{CoreError, FrameworkCommand, Host};

pub(crate) struct CommandHost {
    pub(crate) commands: Rc<RefCell<Vec<WindowCommand>>>,
    pub(crate) app: Option<Box<dyn Host>>,
    pub(crate) windows: Rc<HashMap<String, WindowKey>>,
}

impl CommandHost {
    pub(crate) fn new(
        commands: Rc<RefCell<Vec<WindowCommand>>>,
        windows: HashMap<String, WindowKey>,
    ) -> Self {
        Self {
            commands,
            app: None,
            windows: Rc::new(windows),
        }
    }

    fn app_command(&mut self, name: &'static str) -> Result<(), CoreError> {
        match &mut self.app {
            Some(app) => app.call(name),
            None => Err(CoreError::UnknownCommand(name.to_owned())),
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/lang_builtin_host.rs"));
