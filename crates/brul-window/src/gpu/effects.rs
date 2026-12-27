use std::collections::HashMap;

use brul_gpu::effect::{
    EFFECT_FRAME_SIZE, EffectClock, EffectDef, EffectError, EffectFrame, EffectInstance,
    EffectPhase, Effects, effect_frame_bytes, effect_instance_bytes,
};
use brul_gui::{Dirty, Scene, WidgetId};
use wgpu::{
    BindGroup, BindGroupLayout, Buffer, Device, Queue, RenderPipeline, Sampler, Texture,
    TextureFormat, TextureView,
};

use super::device::{premultiplied_blend, unorm_format};

pub(crate) struct EffectPipeline {
    pub main: RenderPipeline,
    pub advance: Option<RenderPipeline>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct EffectRange {
    pub name: &'static str,
    pub phase: EffectPhase,
    pub start: u32,
    pub count: u32,
}

pub(crate) trait EffectUploads {
    fn write_time(&mut self, time: f32);
    fn write_viewport(&mut self, viewport: [f32; 4]);
    fn write_instances(&mut self, bytes: &[u8]);
}

#[derive(Default)]
pub(crate) struct EffectUploadCache {
    time: Option<f32>,
    viewport: Option<[f32; 4]>,
    instances: Vec<EffectInstance>,
}

impl EffectUploadCache {
    pub(crate) fn sync(
        &mut self,
        uploads: &mut dyn EffectUploads,
        clock: EffectClock,
        viewport: [f32; 4],
        instances: &[EffectInstance],
    ) {
        if self.time != Some(clock.time) {
            uploads.write_time(clock.time);
            self.time = Some(clock.time);
        }
        if self.viewport != Some(viewport) {
            uploads.write_viewport(viewport);
            self.viewport = Some(viewport);
        }
        if self.instances.as_slice() != instances {
            uploads.write_instances(&effect_instance_bytes(instances));
            self.instances.clear();
            self.instances.extend_from_slice(instances);
        }
    }
}

pub(crate) struct EffectWriter<'a> {
    device: &'a Device,
    queue: &'a Queue,
    uniform: &'a Buffer,
    instances: &'a mut Buffer,
    capacity: &'a mut usize,
}

impl<'a> EffectWriter<'a> {
    pub(crate) fn new(
        device: &'a Device,
        queue: &'a Queue,
        uniform: &'a Buffer,
        instances: &'a mut Buffer,
        capacity: &'a mut usize,
    ) -> Self {
        Self {
            device,
            queue,
            uniform,
            instances,
            capacity,
        }
    }
}

impl EffectUploads for EffectWriter<'_> {
    fn write_time(&mut self, time: f32) {
        self.queue
            .write_buffer(self.uniform, 0, &time.to_ne_bytes());
    }

    fn write_viewport(&mut self, viewport: [f32; 4]) {
        let frame = EffectFrame {
            time: 0.0,
            pad: [0.0; 3],
            viewport,
        };
        let bytes = effect_frame_bytes(&frame);
        self.queue
            .write_buffer(self.uniform, 16, &bytes[16..EFFECT_FRAME_SIZE as usize]);
    }

    fn write_instances(&mut self, bytes: &[u8]) {
        if bytes.len() > *self.capacity {
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("brul-effect-instances"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            *self.instances = buffer;
            *self.capacity = bytes.len();
        }
        self.queue.write_buffer(self.instances, 0, bytes);
    }
}

pub(crate) struct EffectTargets {
    pub backdrop: Texture,
    pub backdrop_view: TextureView,
    pub history: [Texture; 2],
    pub history_views: [TextureView; 2],
}

pub(crate) fn history_format(format: TextureFormat) -> TextureFormat {
    unorm_format(format)
}

pub(crate) fn targets(
    device: &Device,
    width: u32,
    height: u32,
    format: TextureFormat,
) -> EffectTargets {
    let backdrop = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("brul-effect-backdrop"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let backdrop_view = backdrop.create_view(&wgpu::TextureViewDescriptor::default());
    let history_format = history_format(format);
    let mut history = Vec::with_capacity(2);
    let mut history_views = Vec::with_capacity(2);
    for index in 0..2 {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(if index == 0 {
                "brul-effect-history-a"
            } else {
                "brul-effect-history-b"
            }),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: history_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        history_views.push(texture.create_view(&wgpu::TextureViewDescriptor::default()));
        history.push(texture);
    }
    EffectTargets {
        backdrop,
        backdrop_view,
        history: [history.remove(0), history.remove(0)],
        history_views: [history_views.remove(0), history_views.remove(0)],
    }
}

pub(crate) fn pipeline(
    device: &Device,
    empty_layout: &BindGroupLayout,
    effect_layout: &BindGroupLayout,
    def: &EffectDef,
    format: TextureFormat,
) -> Result<EffectPipeline, EffectError> {
    let shader = def.compile()?;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(def.name),
        source: wgpu::ShaderSource::Wgsl(shader.source().to_owned().into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("brul-effect-pipeline-layout"),
        bind_group_layouts: &[Some(empty_layout), Some(effect_layout)],
        immediate_size: 0,
    });
    let main = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("brul-effect-main"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("effect_vs"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("effect_fs"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(premultiplied_blend()),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    let advance = shader.has_advance().then(|| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("brul-effect-advance"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("effect_vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("effect_advance_fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: history_format(format),
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    });
    Ok(EffectPipeline { main, advance })
}

pub(crate) fn bind_group(
    device: &Device,
    layout: &BindGroupLayout,
    uniform: &wgpu::Buffer,
    instances: &wgpu::Buffer,
    backdrop: &TextureView,
    history: &TextureView,
    sampler: &Sampler,
) -> BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("brul-effect-bind-group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: uniform,
                    offset: 0,
                    size: None,
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: instances,
                    offset: 0,
                    size: None,
                }),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(backdrop),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(history),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

#[derive(Default)]
pub(crate) struct EffectCache {
    nodes: HashMap<WidgetId, (usize, &'static str, EffectInstance)>,
    pub instances: Vec<EffectInstance>,
    pub ranges: Vec<EffectRange>,
}

impl EffectCache {
    pub(crate) fn update(&mut self, snapshot: &Scene, dirty: &Dirty, effects: &Effects) {
        if dirty.is_full() {
            self.nodes.clear();
            for (at, node) in snapshot.items.iter().enumerate() {
                if let Some(entry) = effect_entry(at, node, effects) {
                    self.nodes.insert(node.id, entry);
                }
            }
        } else {
            for id in dirty {
                if let Some(&at) = snapshot.index.get(&id) {
                    if let Some(entry) = effect_entry(at, &snapshot.items[at], effects) {
                        self.nodes.insert(id, entry);
                    } else {
                        self.nodes.remove(&id);
                    }
                } else {
                    self.nodes.remove(&id);
                }
            }
        }
        let mut definitions: Vec<_> = effects.definitions().iter().collect();
        definitions.sort_by_key(|def| def.phase);
        let entries: Vec<_> = self.nodes.values().collect();
        self.instances.clear();
        self.ranges.clear();
        for def in definitions {
            let mut group: Vec<_> = entries
                .iter()
                .filter(|(_, name, _)| *name == def.name)
                .copied()
                .collect();
            if group.is_empty() {
                continue;
            }
            group.sort_by_key(|(at, _, _)| *at);
            let start = self.instances.len() as u32;
            self.instances
                .extend(group.iter().map(|(_, _, instance)| *instance));
            self.ranges.push(EffectRange {
                name: def.name,
                phase: def.phase,
                start,
                count: group.len() as u32,
            });
        }
    }
}

fn effect_entry(
    at: usize,
    node: &brul_gui::SceneItem,
    effects: &Effects,
) -> Option<(usize, &'static str, EffectInstance)> {
    let spec = node.effect.as_ref()?;
    let def = effects.get(spec.name)?;
    (node.width > 0 && node.height > 0).then_some((
        at,
        def.name,
        EffectInstance {
            bounds: [
                node.x as f32,
                node.y as f32,
                node.width as f32,
                node.height as f32,
            ],
            uv: [0.0, 0.0, 1.0, 1.0],
            params: spec.params,
            meta: [0.0, 1.0, 1.0, 0.0],
            flags: [0; 4],
        },
    ))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use brul_gui::{EffectSpec, Size, TextEngine, Widget, WidgetTree};

    fn spec(name: &'static str) -> EffectSpec {
        EffectSpec {
            name,
            params: [[1.0, 2.0, 3.0, 4.0]; 16],
            animated: false,
        }
    }

    #[test]
    fn effect_instances_are_grouped_by_registered_name() {
        let first = Widget::text("first").effect(spec("a"));
        let second = Widget::text("second").effect(spec("b"));
        let third = Widget::text("third").effect(spec("a"));
        let mut tree = WidgetTree::new(Widget::column(vec![first, second, third]));
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 40,
            },
            1.0,
        )
        .expect("layout");
        let snapshot = tree.snapshot().expect("snapshot");
        static DEFINITIONS: &[EffectDef] = &[
            EffectDef {
                name: "b",
                shader: "",
                animated: false,
                phase: EffectPhase::Overlay,
                slots: 1,
                fields: &[],
            },
            EffectDef {
                name: "a",
                shader: "",
                animated: false,
                phase: EffectPhase::Overlay,
                slots: 1,
                fields: &[],
            },
        ];
        let effects = Effects::new(DEFINITIONS);
        let mut cache = EffectCache::default();
        cache.update(snapshot, &Dirty::all(), &effects);
        let instances = &cache.instances;
        let ranges = &cache.ranges;

        assert_eq!(instances.len(), 3);
        assert_eq!(ranges.len(), 2);
        assert_eq!(ranges[0].name, "b");
        assert_eq!(ranges[0].start, 0);
        assert_eq!(ranges[0].count, 1);
        assert_eq!(ranges[1].name, "a");
        assert_eq!(ranges[1].start, 1);
        assert_eq!(ranges[1].count, 2);
        assert_eq!(instances[0].params[0], [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(instances[0].meta, [0.0, 1.0, 1.0, 0.0]);
        assert!(instances.iter().all(|item| item.bounds[2] > 0.0));
    }

    #[test]
    fn backdrop_ranges_come_before_overlay_ranges() {
        let first = Widget::text("first").effect(spec("a"));
        let second = Widget::text("second").effect(spec("sky"));
        let third = Widget::text("third").effect(spec("sky"));
        let mut tree = WidgetTree::new(Widget::column(vec![first, second, third]));
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 40,
            },
            1.0,
        )
        .expect("layout");
        let snapshot = tree.snapshot().expect("snapshot");
        static DEFINITIONS: &[EffectDef] = &[
            EffectDef {
                name: "a",
                shader: "",
                animated: false,
                phase: EffectPhase::Overlay,
                slots: 1,
                fields: &[],
            },
            EffectDef {
                name: "sky",
                shader: "",
                animated: false,
                phase: EffectPhase::Backdrop,
                slots: 1,
                fields: &[],
            },
        ];
        let effects = Effects::new(DEFINITIONS);
        let mut cache = EffectCache::default();
        cache.update(snapshot, &Dirty::all(), &effects);
        let instances = &cache.instances;
        let ranges = &cache.ranges;

        assert_eq!(instances.len(), 3);
        assert_eq!(ranges.len(), 2);
        assert_eq!(ranges[0].name, "sky");
        assert_eq!(ranges[0].phase, EffectPhase::Backdrop);
        assert_eq!(ranges[0].start, 0);
        assert_eq!(ranges[0].count, 2);
        assert_eq!(ranges[1].name, "a");
        assert_eq!(ranges[1].phase, EffectPhase::Overlay);
        assert_eq!(ranges[1].start, 2);
        assert_eq!(ranges[1].count, 1);
    }

    #[test]
    fn partial_effect_patch_matches_full_rebuild() {
        let first = Widget::text("first").effect(spec("a"));
        let second = Widget::text("second").effect(spec("a"));
        let third = Widget::text("third").effect(spec("b"));
        let mut tree = WidgetTree::new(Widget::column(vec![first, second, third]));
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 40,
            },
            1.0,
        )
        .expect("layout");
        let mut scene = tree.snapshot().expect("snapshot").clone();
        static DEFINITIONS: &[EffectDef] = &[
            EffectDef {
                name: "a",
                shader: "",
                animated: false,
                phase: EffectPhase::Overlay,
                slots: 1,
                fields: &[],
            },
            EffectDef {
                name: "b",
                shader: "",
                animated: false,
                phase: EffectPhase::Overlay,
                slots: 1,
                fields: &[],
            },
        ];
        let effects = Effects::new(DEFINITIONS);
        let mut cache = EffectCache::default();
        cache.update(&scene, &Dirty::all(), &effects);

        let id = scene.items[1].id;
        scene.items[1].effect = Some(spec("b"));
        cache.update(&scene, &Dirty::from_ids([id]), &effects);
        cache.update(&scene, &Dirty::clock(), &effects);

        let mut full = EffectCache::default();
        full.update(&scene, &Dirty::all(), &effects);
        assert_eq!(cache.instances, full.instances);
        assert_eq!(cache.ranges, full.ranges);
    }

    struct Recorder {
        writes: Rc<RefCell<Vec<String>>>,
    }

    impl Recorder {
        fn new(writes: &Rc<RefCell<Vec<String>>>) -> Self {
            Self {
                writes: Rc::clone(writes),
            }
        }
    }

    impl EffectUploads for Recorder {
        fn write_time(&mut self, time: f32) {
            self.writes.borrow_mut().push(format!("time {time}"));
        }

        fn write_viewport(&mut self, viewport: [f32; 4]) {
            self.writes
                .borrow_mut()
                .push(format!("viewport {}", viewport[0]));
        }

        fn write_instances(&mut self, bytes: &[u8]) {
            self.writes
                .borrow_mut()
                .push(format!("instances {}", bytes.len()));
        }
    }

    fn effect_instance() -> EffectInstance {
        EffectInstance {
            bounds: [0.0, 0.0, 8.0, 8.0],
            uv: [0.0, 0.0, 1.0, 1.0],
            params: [[0.0; 4]; 16],
            meta: [0.0, 1.0, 1.0, 0.0],
            flags: [0; 4],
        }
    }

    #[test]
    fn animation_frames_only_upload_the_clock() {
        let writes = Rc::new(RefCell::new(Vec::new()));
        let mut uploads = Recorder::new(&writes);
        let mut cache = EffectUploadCache::default();
        let instances = [effect_instance()];
        let viewport = [800.0, 600.0, 0.0, 0.0];
        for time in [0.0, 0.016, 0.032] {
            cache.sync(&mut uploads, EffectClock { time }, viewport, &instances);
        }
        let expected: Vec<String> = [
            "time 0",
            "viewport 800",
            "instances 320",
            "time 0.016",
            "time 0.032",
        ]
        .iter()
        .map(|entry| (*entry).to_owned())
        .collect();
        assert_eq!(*writes.borrow(), expected);
    }

    #[test]
    fn an_unchanged_effect_uploads_nothing() {
        let writes = Rc::new(RefCell::new(Vec::new()));
        let mut uploads = Recorder::new(&writes);
        let mut cache = EffectUploadCache::default();
        let instances = [effect_instance()];
        let viewport = [800.0, 600.0, 0.0, 0.0];
        for _ in 0..3 {
            cache.sync(
                &mut uploads,
                EffectClock { time: 1.5 },
                viewport,
                &instances,
            );
        }
        let expected: Vec<String> = ["time 1.5", "viewport 800", "instances 320"]
            .iter()
            .map(|entry| (*entry).to_owned())
            .collect();
        assert_eq!(*writes.borrow(), expected);
    }
}
