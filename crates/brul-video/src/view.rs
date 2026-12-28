use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use brul_gui::{Texture, Widget};

use brul_runtime::{AttachState, Build, Built, ComponentHandle, ViewError};

use crate::decoder::{DecodeError, Decoder, Frame, Frames, Gif};
use crate::player::Player;

fn decoder(source: &str) -> Result<(Box<dyn Decoder>, Frame), DecodeError> {
    if source.to_ascii_lowercase().ends_with(".gif") {
        let gif = Gif::open(source)?;
        let first = gif.first();
        return Ok((Box::new(gif), first));
    }
    let image = image::open(source)?.to_rgba8();
    let (width, height) = image.dimensions();
    let frame = Frame::rgba(width, height, image.into_raw(), Duration::from_millis(100));
    let first = frame.clone();
    let frames = Frames::once(vec![frame])?;
    Ok((Box::new(frames), first))
}

#[derive(Default)]
pub struct VideoStates {
    player: RefCell<Option<Rc<Player>>>,
}

impl AttachState<Rc<Player>> for VideoStates {
    fn attach_cell(&self) -> &RefCell<Option<Rc<Player>>> {
        &self.player
    }
}

pub fn view<A: AttachState<Rc<Player>>>(
    _theme: Option<&str>,
    build: &mut Build<A>,
    component: &ComponentHandle,
) -> Result<Built, ViewError> {
    let source = component
        .borrow_mut()
        .slot::<String>("source", String::new())?
        .get();
    let playing = component.borrow_mut().slot::<bool>("playing", false)?.get();
    let (decoder, first) = decoder(&source)?;
    let sink = build.event_sink();
    let id = build.state_id();
    let cell = build.attach_cell::<Rc<Player>>();
    let mut slot = cell.borrow_mut();
    let player = slot.get_or_insert_with(|| Rc::new(Player::new(id, decoder, first, sink)));
    player.set_playing(playing);
    let width = player.width();
    let height = player.height();
    let external: Rc<dyn brul_gui::ExternalTexture> = (*player).clone();
    let texture = Texture::from_external(width, height, external)?;
    Ok(Built {
        widget: Widget::image(texture),
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}
