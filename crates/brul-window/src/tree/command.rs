use crate::surface::Surface;
use crate::window::{TimerCommand, WindowCommand, WindowError};

use super::{Step, Timer, TreeApp};

impl<E> TreeApp<E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
{
    pub(super) fn run_commands(
        &mut self,
        surface: &dyn Surface,
        commands: &[WindowCommand],
    ) -> Step {
        for command in commands {
            match command {
                WindowCommand::Close => return Step::Close,
                WindowCommand::Open(key) => return Step::Open(*key),
                WindowCommand::Drag => {
                    if let Err(error) = self.start_drag(surface) {
                        return self.fail(error.into());
                    }
                }
                WindowCommand::Show => {
                    self.revealed = true;
                    surface.set_visible(true);
                }
                WindowCommand::Hide => {
                    self.revealed = true;
                    surface.set_visible(false);
                }
                WindowCommand::Focus => surface.focus(),
                WindowCommand::Timer(TimerCommand::Start {
                    id,
                    owner,
                    function,
                    interval,
                    kind,
                }) => {
                    self.timers.push(Timer::new(
                        self.now(),
                        *id,
                        *interval,
                        *owner,
                        function.clone(),
                        *kind,
                    ));
                }
                WindowCommand::Timer(TimerCommand::Cancel { id, owner }) => {
                    super::cancel(&mut self.timers, *owner, *id);
                }
                WindowCommand::AlwaysOnTop(on_top) => surface.set_always_on_top(*on_top),
                #[cfg(debug_assertions)]
                WindowCommand::CaptureFrame {
                    label,
                    after_frames,
                } => {
                    let label: String = label
                        .chars()
                        .map(|character| {
                            if character.is_ascii_alphanumeric()
                                || character == '-'
                                || character == '_'
                            {
                                character
                            } else {
                                '_'
                            }
                        })
                        .collect();
                    self.captures.push(super::PendingCapture {
                        label,
                        at_frame: self.present.frames() + *after_frames,
                    });
                    self.redraw_pending = true;
                }
                #[cfg(not(debug_assertions))]
                WindowCommand::CaptureFrame { .. } => {}
            }
        }
        Step::Continue
    }
}
