use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use brul_gui::{Advance, ExternalTexture, Revision, Texture, TextureSnapshot, Widget, WidgetTree};

struct Frames {
    advances: Cell<usize>,
}

impl ExternalTexture for Frames {
    fn snapshot(&self) -> Rc<TextureSnapshot> {
        Rc::new(TextureSnapshot::rgba(Revision::START, vec![1, 2, 3, 4]))
    }

    fn advance(&self, _delta: Duration) -> Advance {
        let count = self.advances.get() + 1;
        self.advances.set(count);
        Advance {
            changed: count <= 2,
            animating: count < 2,
        }
    }
}

fn tree_with(frames: Rc<Frames>) -> WidgetTree {
    let texture = Rc::new(
        Texture::from_external(1, 1, Rc::clone(&frames) as Rc<dyn ExternalTexture>)
            .expect("texture"),
    );
    WidgetTree::new(Widget::image(texture))
}

#[test]
fn an_external_texture_advances_once_per_tree_frame_and_stops_animating() {
    let frames = Rc::new(Frames {
        advances: Cell::new(0),
    });
    let mut tree = tree_with(Rc::clone(&frames));
    let delta = Duration::from_millis(16);

    assert!(!tree.animating());
    assert!(tree.advance(delta));
    assert!(tree.animating());
    assert_eq!(frames.advances.get(), 1);

    assert!(tree.advance(delta));
    assert!(!tree.animating());
    assert_eq!(frames.advances.get(), 2);

    assert!(!tree.advance(delta));
    assert!(!tree.animating());
    assert_eq!(frames.advances.get(), 3);
}

#[test]
fn a_shared_external_texture_advances_once_per_frame() {
    let frames = Rc::new(Frames {
        advances: Cell::new(0),
    });
    let texture = Rc::new(
        Texture::from_external(1, 1, Rc::clone(&frames) as Rc<dyn ExternalTexture>)
            .expect("texture"),
    );
    let mut tree = WidgetTree::new(Widget::structure(vec![
        Widget::image(Rc::clone(&texture)),
        Widget::image(texture),
    ]));

    tree.advance(Duration::from_millis(16));

    assert_eq!(frames.advances.get(), 1);
}

#[test]
fn replacing_an_external_image_stops_advancing_the_source() {
    let frames = Rc::new(Frames {
        advances: Cell::new(0),
    });
    let texture = Rc::new(
        Texture::from_external(1, 1, Rc::clone(&frames) as Rc<dyn ExternalTexture>)
            .expect("texture"),
    );
    let id = brul_gui::WidgetId::new(3);
    let mut tree = WidgetTree::new(Widget::image(texture).with_id(id));
    let delta = Duration::from_millis(16);

    assert!(tree.advance(delta));
    assert_eq!(frames.advances.get(), 1);

    let plain = Rc::new(Texture::empty());
    assert!(tree.set_image(id, plain.into()));
    assert!(!tree.advance(delta));
    assert!(!tree.animating());
    assert_eq!(frames.advances.get(), 1);
}
