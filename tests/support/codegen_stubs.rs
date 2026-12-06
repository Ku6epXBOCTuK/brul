pub struct Host;

impl brul::Host for Host {
    fn call(
        &mut self,
        _name: &str,
        _arguments: &[brul::Value],
    ) -> Result<brul::Value, brul::Error> {
        Ok(brul::Value::Null)
    }
}

brul::effect! {
    name: "cover",
    shader: "../effects/cover.wgsl",
    pub struct CoverParams {
        pub speed: f32,
    }
}

#[brul::command]
pub fn capitalize(_host: &Host, value: String) -> Result<String, brul::Error> {
    Ok(value)
}

#[brul::command]
pub fn double(_host: &Host, value: f64) -> Result<f64, brul::Error> {
    Ok(value)
}

#[brul::widget(name = "Gauge", events(changed: [Number]))]
pub fn gauge(
    _theme: Option<&str>,
    _build: &mut brul::Build,
    _component: &brul::ComponentHandle,
    value: f64,
    label: String,
) -> Result<brul::Built, brul::ViewError> {
    let widget = brul::gui::Widget::text(format!("{label}: {value}"));
    Ok(brul::Built {
        widget,
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

macro_rules! attachment {
    ($spec:ident, $apply:ident, $event:ident, $raw_event:ident, $cleanup:ident $(,)?) => {
        pub fn $apply(
            _ctx: &brul::CapabilityContext,
            _params: &[brul::Dyn],
        ) -> Result<(), brul::ViewError> {
            Ok(())
        }

        pub fn $event(_ctx: &brul::CapabilityContext, _event: &brul::UiEvent) -> brul::HookResult {
            Ok(brul::Dispatch::CONTINUE)
        }

        pub fn $raw_event(
            _ctx: &brul::CapabilityContext,
            _event: &brul::RawUiEvent,
        ) -> brul::HookResult {
            Ok(brul::Dispatch::CONTINUE)
        }

        pub fn $cleanup(_ctx: &brul::CapabilityContext) {}

        pub const $spec: brul::Attachment = brul::Attachment {
            events: brul::EventSet::empty(),
            raw_events: brul::RawEventSet::empty(),
            apply: $apply,
            event: $event,
            raw_event: $raw_event,
            cleanup: $cleanup,
        };
    };
}

attachment!(
    __BRUL_ATTACH_CUSTOM_EDITOR,
    __brul_attach_custom_editor_apply,
    __brul_attach_custom_editor_event,
    __brul_attach_custom_editor_raw_event,
    __brul_attach_custom_editor_cleanup,
);
attachment!(
    __BRUL_ATTACH_KEYS,
    __brul_attach_keys_apply,
    __brul_attach_keys_event,
    __brul_attach_keys_raw_event,
    __brul_attach_keys_cleanup,
);
attachment!(
    __BRUL_ATTACH_WAVEFORM,
    __brul_attach_waveform_apply,
    __brul_attach_waveform_event,
    __brul_attach_waveform_raw_event,
    __brul_attach_waveform_cleanup,
);
attachment!(
    __BRUL_ATTACH_KEYBOARD,
    __brul_attach_keyboard_apply,
    __brul_attach_keyboard_event,
    __brul_attach_keyboard_raw_event,
    __brul_attach_keyboard_cleanup,
);

pub fn state_probe_apply(
    ctx: &brul::CapabilityContext,
    params: &[brul::Dyn],
) -> Result<(), brul::ViewError> {
    let amount = params.first().expect("amount param").as_number()? as i32;
    ctx.set_state::<i32>(amount);
    Ok(())
}

fn state_probe_event(_ctx: &brul::CapabilityContext, _event: &brul::UiEvent) -> brul::HookResult {
    Ok(brul::Dispatch::CONTINUE)
}

fn state_probe_raw_event(
    _ctx: &brul::CapabilityContext,
    _event: &brul::RawUiEvent,
) -> brul::HookResult {
    Ok(brul::Dispatch::CONTINUE)
}

fn state_probe_cleanup(_ctx: &brul::CapabilityContext) {}

pub const __BRUL_ATTACH_STATE_PROBE: brul::Attachment = brul::Attachment {
    events: brul::EventSet::empty(),
    raw_events: brul::RawEventSet::empty(),
    apply: state_probe_apply,
    event: state_probe_event,
    raw_event: state_probe_raw_event,
    cleanup: state_probe_cleanup,
};
