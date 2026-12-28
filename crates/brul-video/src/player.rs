use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use brul_frame::{CpuPlanes, VideoFrame, YuvColor};
use brul_gui::{Advance, ExternalTexture, Revision, TextureFrame, TextureSnapshot};
use brul_runtime::{EventSink, StateId, emit_widget_event};

use crate::decoder::{Decoder, Frame, FrameData};

struct Inner {
    decoder: Box<dyn Decoder>,
    playing: bool,
    elapsed: Duration,
    next: Duration,
}

pub struct Player {
    state: StateId,
    sink: Option<Arc<dyn EventSink>>,
    snapshot: RefCell<Rc<TextureSnapshot>>,
    width: Cell<u32>,
    height: Cell<u32>,
    inner: RefCell<Inner>,
}

impl Player {
    pub fn new(
        state: StateId,
        decoder: Box<dyn Decoder>,
        first: Frame,
        sink: Option<Arc<dyn EventSink>>,
    ) -> Self {
        let width = first.width;
        let height = first.height;
        let next = first.duration;
        Self {
            state,
            sink,
            snapshot: RefCell::new(snapshot(
                Revision::START.next(),
                (width, height),
                first.data,
            )),
            width: Cell::new(width),
            height: Cell::new(height),
            inner: RefCell::new(Inner {
                decoder,
                playing: true,
                elapsed: Duration::ZERO,
                next,
            }),
        }
    }

    pub fn width(&self) -> u32 {
        self.width.get()
    }

    pub fn height(&self) -> u32 {
        self.height.get()
    }

    pub fn is_playing(&self) -> bool {
        self.inner.borrow().playing
    }

    pub fn set_playing(&self, playing: bool) {
        self.inner.borrow_mut().playing = playing;
    }
}

impl ExternalTexture for Player {
    fn snapshot(&self) -> Rc<TextureSnapshot> {
        Rc::clone(&self.snapshot.borrow())
    }

    fn advance(&self, delta: Duration) -> Advance {
        let mut inner = self.inner.borrow_mut();
        if !inner.playing {
            return Advance::default();
        }
        inner.elapsed += delta;
        let mut changed = false;
        while inner.elapsed >= inner.next {
            let Some(frame) = inner.decoder.next() else {
                inner.playing = false;
                emit_widget_event(&self.sink, self.state, "ended");
                break;
            };
            if frame.width != self.width.get() || frame.height != self.height.get() {
                inner.playing = false;
                emit_widget_event(&self.sink, self.state, "ended");
                break;
            }
            let next = frame.duration;
            let due = inner.next;
            inner.elapsed -= due;
            inner.next = next;
            let revision = self.snapshot.borrow().revision.next();
            *self.snapshot.borrow_mut() =
                snapshot(revision, (self.width.get(), self.height.get()), frame.data);
            changed = true;
        }
        Advance {
            changed,
            animating: inner.playing,
        }
    }
}

fn snapshot(revision: Revision, size: (u32, u32), data: FrameData) -> Rc<TextureSnapshot> {
    let frame = match data {
        FrameData::Rgba(pixels) => TextureFrame::Rgba(Rc::from(pixels)),
        FrameData::Yuv420 { y, u, v, strides } => {
            let video = VideoFrame::from_cpu(
                CpuPlanes::I420 {
                    y: Arc::from(y),
                    u: Arc::from(u),
                    v: Arc::from(v),
                    strides,
                },
                size,
                YuvColor::BT709_LIMITED,
            )
            .expect("decoder video frame");
            TextureFrame::Video(Some(Arc::new(video)))
        }
    };
    Rc::new(TextureSnapshot { revision, frame })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;
    use crate::decoder::Frames;

    #[derive(Default)]
    struct Recorder(Arc<Mutex<Vec<&'static str>>>);

    impl EventSink for Recorder {
        fn widget(&self, _state: StateId, event: &'static str) {
            self.0
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .push(event);
        }
    }

    fn frame(pixel: u8) -> Frame {
        Frame::rgba(
            1,
            1,
            vec![pixel, pixel, pixel, 255],
            Duration::from_millis(5),
        )
    }

    fn rgba(snapshot: &TextureSnapshot) -> &[u8] {
        let TextureFrame::Rgba(pixels) = &snapshot.frame else {
            panic!("expected rgba frame");
        };
        pixels
    }

    #[test]
    fn a_player_advances_one_frame_per_elapsed_duration() {
        let decoder = Frames::once(vec![frame(10), frame(20)]).unwrap();
        let player = Player::new(
            StateId::source("test", "one"),
            Box::new(decoder),
            frame(10),
            None,
        );

        let first = player.snapshot();
        assert_eq!(first.revision, Revision::START.next());
        for _ in 0..4 {
            let snapshot = player.snapshot();
            assert_eq!(snapshot.revision, first.revision);
            assert_eq!(rgba(&snapshot)[0], 10);
        }
        let pending = player.advance(Duration::from_millis(1));
        assert!(!pending.changed);
        assert!(pending.animating);
        assert_eq!(player.snapshot().revision, first.revision);

        assert!(player.advance(Duration::from_millis(20)).changed);
        let second = player.snapshot();
        assert_eq!(second.revision, first.revision.next().next());
        assert_eq!(rgba(&second)[0], 20);
        assert!(!player.is_playing());
        let finished = player.advance(Duration::from_millis(20));
        assert!(!finished.changed);
        assert!(!finished.animating);
        assert_eq!(player.snapshot().revision, second.revision);
    }

    #[test]
    fn a_finished_player_emits_ended_once() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(Recorder(Arc::clone(&events)));
        let decoder = Frames::once(vec![frame(10)]).unwrap();
        let player = Player::new(
            StateId::source("test", "two"),
            Box::new(decoder),
            frame(10),
            Some(sink),
        );

        assert!(player.advance(Duration::from_millis(20)).changed);
        assert_eq!(player.snapshot().revision, player.snapshot().revision);
        assert!(!player.is_playing());
        assert_eq!(*events.lock().unwrap(), vec!["ended"]);

        assert!(!player.advance(Duration::from_millis(20)).changed);
        assert_eq!(*events.lock().unwrap(), vec!["ended"]);
    }
}
