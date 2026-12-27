use brul::{
    Backend, DispatchEvent, GpuFrame, RawHandlers, RawWindowDef, RunError, WindowConfig,
    WindowContent, WindowDef, WindowError, WindowSettings, wgpu,
};

pub const WIDTH: u32 = 640;
pub const HEIGHT: u32 = 480;
pub const TITLE: &str = "Empty probe";

#[derive(Default)]
pub struct EmptyApp;

pub fn draw(frame: &GpuFrame<'_>, _app: &EmptyApp) -> Result<(), WindowError> {
    let mut encoder = frame
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("empty probe clear"),
        });
    {
        let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("empty probe pass"),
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
}

pub fn on_event(_event: &DispatchEvent, _app: &EmptyApp) -> Result<(), RunError> {
    Ok(())
}

pub fn settings() -> WindowSettings {
    WindowSettings {
        backend: Backend::Gpu,
        title: TITLE.to_owned(),
        width: WIDTH,
        height: HEIGHT,
        header_height: 0,
        frameless: false,
        ..WindowSettings::default()
    }
}

pub fn window() -> WindowDef<EmptyApp> {
    WindowDef {
        name: "empty",
        config: WindowConfig::from(settings()),
        content: WindowContent::raw(draw, on_event),
    }
}

pub fn raw_window() -> RawWindowDef<EmptyApp> {
    RawWindowDef {
        name: "empty",
        config: WindowConfig::from(settings()),
        handlers: RawHandlers::new(draw, on_event),
    }
}
