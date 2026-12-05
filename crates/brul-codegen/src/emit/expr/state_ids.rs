use std::collections::HashMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct StateKey {
    pub(crate) module: String,
    pub(crate) path: String,
}

impl StateKey {
    pub(crate) fn literal(&self) -> String {
        literal(&self.module, &self.path)
    }
}

#[derive(Default)]
pub(crate) struct StateIds {
    occurrences: HashMap<(String, String), usize>,
}

impl StateIds {
    pub(crate) fn allocate(&mut self, module: &str, path: &str) -> StateKey {
        let count = self
            .occurrences
            .entry((module.to_owned(), path.to_owned()))
            .or_insert(0);
        let allocated = if *count == 0 {
            path.to_owned()
        } else {
            child(path, &count.to_string())
        };
        *count += 1;
        StateKey {
            module: module.to_owned(),
            path: allocated,
        }
    }
}

fn literal(module: &str, path: &str) -> String {
    format!("brul::StateId::source({module:?}, {path:?})")
}

pub(crate) fn child(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_and_slot_gets_its_own_id() {
        let first = StateKey {
            module: "module".into(),
            path: child("Widget", "attach:editor"),
        };
        let second = StateKey {
            module: "module".into(),
            path: child("Widget", "attach:keyboard"),
        };
        let other_widget = StateKey {
            module: "module".into(),
            path: child("Other", "attach:editor"),
        };
        let other_module = StateKey {
            module: "other".into(),
            path: child("Widget", "attach:editor"),
        };

        assert_ne!(first.literal(), second.literal());
        assert_ne!(first.literal(), other_widget.literal());
        assert_ne!(first.literal(), other_module.literal());
        assert_eq!(
            first.literal(),
            StateKey {
                module: "module".into(),
                path: child("Widget", "attach:editor"),
            }
            .literal()
        );
    }

    #[test]
    fn repeated_paths_get_distinct_keys_and_the_first_keeps_its_path() {
        let mut ids = StateIds::default();
        let first = ids.allocate("module", "Canvas/view");
        let second = ids.allocate("module", "Canvas/view");
        let third = ids.allocate("module", "Canvas/view");

        assert_eq!(
            first.literal(),
            "brul::StateId::source(\"module\", \"Canvas/view\")"
        );
        assert_ne!(first.literal(), second.literal());
        assert_ne!(second.literal(), third.literal());
        assert_eq!(ids.allocate("other", "Canvas/view").path, "Canvas/view");
    }
}
