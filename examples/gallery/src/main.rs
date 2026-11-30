mod generated;

fn main() -> brul::ExampleExit {
    brul::Example::new(
        generated::windows(),
        generated::script(),
        generated::names(),
    )
    .run()
}

#[cfg(test)]
mod tests {
    use super::generated;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn the_gallery_has_one_window() {
        let windows = generated::windows();
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].name, "KitGallery");
    }

    #[test]
    fn the_generated_view_builds() {
        let reactive = brul::Reactive::new();
        let graph = reactive.handle();
        let component: brul::ComponentHandle = Rc::new(RefCell::new(brul::Component::new(graph)));
        component.borrow_mut().set_names(generated::names());
        let mut build = brul::Build::new(brul::Services::default());
        generated::kit_gallery_view(Some(generated::ThemeId::Dark), &mut build, &component)
            .expect("generated gallery view");
    }
}
