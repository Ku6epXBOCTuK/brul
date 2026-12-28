use std::rc::Rc;

use brul::headless::RawHeadless;
use brul::{
    Backend, DispatchEvent, NativeWindowContent, RawEvent, RawHandlers, RawRuntime, RawUiEvent,
    RawWindowDef, RunError, WindowConfig, WindowKey, WindowSettings, wgpu,
};
use brul_gui::Size;

fn runtime() -> RawRuntime<()> {
    let def = RawWindowDef {
        name: "empty",
        config: WindowConfig::from(WindowSettings {
            backend: Backend::Gpu,
            title: "Empty probe".to_owned(),
            ..WindowSettings::default()
        }),
        handlers: RawHandlers::new(
            |frame, _| {
                let mut encoder =
                    frame
                        .device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("brul-empty"),
                        });
                {
                    let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("brul-empty-clear"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: frame.view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color {
                                    r: 0.08,
                                    g: 0.10,
                                    b: 0.14,
                                    a: 1.0,
                                }),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                }
                frame.queue.submit(Some(encoder.finish()));
                Ok(())
            },
            |_, _| Ok(()),
        ),
    };
    RawRuntime::with_app(vec![def], Rc::new(())).expect("runtime")
}

#[test]
fn raw_window_renders_the_float_clear_color_without_a_widget_tree() {
    let mut runtime = runtime();
    let config = runtime.config(WindowKey(0)).expect("raw window config");
    let body = runtime.create(WindowKey(0)).expect("raw window body");
    assert!(body.platform.is_none());
    let NativeWindowContent::Raw(mut draw) = body.content else {
        panic!("raw content was replaced by a widget tree");
    };

    let size = Size {
        width: 4,
        height: 2,
    };
    let mut headless = RawHeadless::new(config, size).expect("headless raw GPU");
    headless.render_raw(&mut *draw).expect("raw frame");
    let pixels = headless.pixels().expect("frame readback");
    assert_eq!(pixels.len(), 4 * 2 * 4);
    for pixel in pixels.as_chunks::<4>().0 {
        assert_eq!(*pixel, [20, 25, 36, 255]);
    }
}

#[test]
fn raw_events_reach_the_handler_without_a_ui() {
    let mut runtime = runtime();
    let _ = runtime.create(WindowKey(0)).expect("raw window spec");
    let events = [DispatchEvent::Raw(RawUiEvent::window(RawEvent::paste(
        "hi".to_owned(),
    )))];
    assert!(runtime.dispatch(WindowKey(0), &events).is_ok());
    runtime.close(WindowKey(0));
    assert!(matches!(
        runtime.dispatch(WindowKey(0), &events),
        Err(RunError::UnknownWindow(WindowKey(0)))
    ));
}
