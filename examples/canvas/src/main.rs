mod generated;
mod painter;

pub use painter::{
    __BRUL_ATTACH_WAVEFORM, __brul_attach_waveform_apply, __brul_attach_waveform_cleanup,
    __brul_attach_waveform_event, __brul_attach_waveform_raw_event,
};

fn main() -> brul::ExampleExit {
    brul::Example::new(
        generated::windows(),
        generated::script(),
        generated::names(),
    )
    .run()
}
