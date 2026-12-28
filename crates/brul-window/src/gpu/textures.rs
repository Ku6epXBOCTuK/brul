use std::collections::HashMap;
use std::rc::Rc;

use brul_frame::{PixelFilter, VideoFrame};
use brul_gpu::video::{VideoParamsUniform, VideoPipelineKind};
use brul_gui::{Atlas, Revision, Texture, TextureFrame, TextureRegion, TextureSnapshot};

pub(super) enum ImageBindGroup {
    Quad(wgpu::BindGroup),
    Video {
        shared: wgpu::BindGroup,
        planes: wgpu::BindGroup,
        kind: VideoPipelineKind,
    },
}

pub(super) struct Textures {
    atlas: Option<AtlasTexture>,
    images: HashMap<usize, ImageTexture>,
    frame_index: u64,
    layout: wgpu::BindGroupLayout,
    video_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    video_sampler: wgpu::Sampler,
    dummy: wgpu::Texture,
}

struct AtlasTexture {
    texture: wgpu::Texture,
    width: u32,
    height: u32,
    revision: u64,
    bind_group: Option<wgpu::BindGroup>,
}

struct ImageTexture {
    texture: wgpu::Texture,
    bind_group: Option<wgpu::BindGroup>,
    revision: Option<Revision>,
    last_frame: u64,
}

pub(super) struct Resources<'a> {
    pub(super) device: &'a wgpu::Device,
    pub(super) queue: &'a wgpu::Queue,
    pub(super) viewport: &'a wgpu::Buffer,
    pub(super) clips: &'a wgpu::Buffer,
    pub(super) instances: &'a wgpu::Buffer,
    pub(super) quad_index: &'a wgpu::Buffer,
}

impl Textures {
    pub(super) fn new(
        layout: wgpu::BindGroupLayout,
        video_layout: wgpu::BindGroupLayout,
        sampler: wgpu::Sampler,
        video_sampler: wgpu::Sampler,
        device: &wgpu::Device,
    ) -> Self {
        let dummy = create_texture(device, 1, 1);
        Self {
            atlas: None,
            images: HashMap::new(),
            frame_index: 0,
            layout,
            video_layout,
            sampler,
            video_sampler,
            dummy,
        }
    }

    pub(super) fn tick(&mut self) {
        self.frame_index += 1;
        self.images
            .retain(|_, cache| cache.last_frame + 120 >= self.frame_index);
        if self.images.len() > 256 {
            let mut oldest: Vec<_> = self
                .images
                .iter()
                .map(|(&key, cache)| (cache.last_frame, key))
                .collect();
            oldest.sort_unstable();
            for (_, key) in oldest.into_iter().take(self.images.len() - 256) {
                self.images.remove(&key);
            }
        }
    }

    pub(super) fn invalidate(&mut self) {
        if let Some(cache) = &mut self.atlas {
            cache.bind_group = None;
        }
        for cache in self.images.values_mut() {
            cache.bind_group = None;
        }
    }

    pub(super) fn atlas(&mut self, atlas: &Atlas, res: &Resources<'_>) -> &wgpu::BindGroup {
        if self
            .atlas
            .as_ref()
            .is_none_or(|cache| cache.width != atlas.width() || cache.height != atlas.height())
        {
            self.atlas = Some(AtlasTexture {
                texture: create_texture(res.device, atlas.width(), atlas.height()),
                width: atlas.width(),
                height: atlas.height(),
                revision: u64::MAX,
                bind_group: None,
            });
        }
        let cache = self.atlas.as_mut().expect("atlas texture");
        if cache.revision != atlas.revision() {
            upload_texture(
                res.queue,
                &cache.texture,
                TextureRegion::full(cache.width, cache.height),
                atlas.pixels(),
            );
            cache.revision = atlas.revision();
        }
        if cache.bind_group.is_none() {
            cache.bind_group = Some(quad_bind_group(
                &self.layout,
                &self.sampler,
                res,
                &cache.texture,
            ));
        }
        cache.bind_group.as_ref().expect("atlas bind group")
    }

    pub(super) fn image_bind_group(
        &mut self,
        source: &Rc<Texture>,
        snapshot: &TextureSnapshot,
        filter: PixelFilter,
        res: &Resources<'_>,
    ) -> ImageBindGroup {
        match &snapshot.frame {
            TextureFrame::Video(Some(frame)) => ImageBindGroup::Video {
                shared: quad_bind_group(&self.layout, &self.sampler, res, &self.dummy),
                planes: video_bind_group(&self.video_layout, &self.video_sampler, frame, res),
                kind: VideoPipelineKind::new(frame.format(), filter),
            },
            TextureFrame::Video(None) => ImageBindGroup::Quad(quad_bind_group(
                &self.layout,
                &self.sampler,
                res,
                &self.dummy,
            )),
            TextureFrame::Rgba(pixels) => ImageBindGroup::Quad(
                self.rgba_bind_group(source, snapshot.revision, pixels, res)
                    .clone(),
            ),
        }
    }

    fn rgba_bind_group(
        &mut self,
        source: &Rc<Texture>,
        revision: Revision,
        pixels: &Rc<[u8]>,
        res: &Resources<'_>,
    ) -> &wgpu::BindGroup {
        let key = Rc::as_ptr(source) as usize;
        let frame = self.frame_index;
        let cache = self.images.entry(key).or_insert_with(|| {
            let texture = create_texture(res.device, source.width(), source.height());
            ImageTexture {
                texture,
                bind_group: None,
                revision: None,
                last_frame: frame,
            }
        });
        if cache.revision != Some(revision) {
            let (region, uploaded) = match source.take_dirty() {
                Some((dirty, region, dirty_pixels))
                    if dirty == revision && cache.revision.is_some() =>
                {
                    (region, dirty_pixels)
                }
                _ => (
                    TextureRegion::full(source.width(), source.height()),
                    pixels.to_vec(),
                ),
            };
            upload_texture(res.queue, &cache.texture, region, &uploaded);
            cache.revision = Some(revision);
        }
        cache.last_frame = frame;
        if cache.bind_group.is_none() {
            cache.bind_group = Some(quad_bind_group(
                &self.layout,
                &self.sampler,
                res,
                &cache.texture,
            ));
        }
        cache.bind_group.as_ref().expect("image bind group")
    }
}

fn quad_bind_group(
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    res: &Resources<'_>,
    texture: &wgpu::Texture,
) -> wgpu::BindGroup {
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    res.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("brul-quad-bind-group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: res.viewport,
                    offset: 0,
                    size: None,
                }),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: res.clips,
                    offset: 0,
                    size: None,
                }),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: res.instances,
                    offset: 0,
                    size: None,
                }),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: res.quad_index,
                    offset: 0,
                    size: None,
                }),
            },
        ],
    })
}

fn video_bind_group(
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    frame: &VideoFrame,
    res: &Resources<'_>,
) -> wgpu::BindGroup {
    let views = frame.views(res.device, res.queue);
    let params = VideoParamsUniform::from(frame.params());
    let buffer = res.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("brul-video-params"),
        size: size_of::<VideoParamsUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    res.queue
        .write_buffer(&buffer, 0, bytemuck::bytes_of(&params));
    res.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("brul-video-bind-group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&views.y),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&views.u),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&views.v),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: None,
                }),
            },
        ],
    })
}

fn create_texture(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("brul-quad-texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn upload_texture(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    region: TextureRegion,
    pixels: &[u8],
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: region.x,
                y: region.y,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(region.width * 4),
            rows_per_image: Some(region.height),
        },
        wgpu::Extent3d {
            width: region.width,
            height: region.height,
            depth_or_array_layers: 1,
        },
    );
}

#[cfg(test)]
mod tests {
    use brul_frame::VideoFormat;

    use super::*;

    #[test]
    fn rgba_pixels_are_copied_for_upload() {
        let texture = Texture::from_rgba(1, 1, &[1, 2, 3, 4]).expect("texture");
        let snapshot = texture.snapshot();
        let TextureFrame::Rgba(pixels) = &snapshot.frame else {
            panic!("rgba frame");
        };
        assert_eq!(&**pixels, &[1, 2, 3, 4]);
    }

    #[test]
    fn video_format_selects_the_pipeline_kind() {
        assert_eq!(
            VideoPipelineKind::new(VideoFormat::I420, PixelFilter::Linear),
            VideoPipelineKind::I420Linear
        );
        assert_eq!(
            VideoPipelineKind::new(VideoFormat::Nv12, PixelFilter::Nearest),
            VideoPipelineKind::Nv12Nearest
        );
    }
}
