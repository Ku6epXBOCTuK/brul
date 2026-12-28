use std::rc::Rc;
use std::time::Duration;

use brul_gui::{
    Advance, Color, ExternalTexture, Texture, TextureError, TextureRegion, TextureSnapshot,
};

const PNG: &[u8] = brul_test_fixtures::TINT_PNG;

struct External;

impl ExternalTexture for External {
    fn snapshot(&self) -> Rc<TextureSnapshot> {
        Rc::new(TextureSnapshot::rgba(Default::default(), vec![0; 4]))
    }

    fn advance(&self, _delta: Duration) -> Advance {
        Advance::default()
    }
}

#[test]
fn decodes_png_to_rgba() {
    let texture = Texture::from_png(PNG).expect("decode png");

    assert_eq!(texture.width(), 2);
    assert_eq!(texture.height(), 2);
    assert_eq!(texture.rgba().expect("rgba").len(), 16);
    assert_eq!(texture.color_at(0, 0), Some(Color::rgba(255, 0, 0, 255)));
    assert_eq!(texture.color_at(1, 0), Some(Color::rgba(0, 255, 0, 255)));
    assert_eq!(texture.color_at(0, 1), Some(Color::rgba(0, 0, 255, 128)));
    assert_eq!(texture.color_at(1, 1), Some(Color::rgba(255, 255, 255, 0)));
}

#[test]
fn tint_multiplies_rgba_without_touching_raw_pixels() {
    let texture = Texture::from_rgba(1, 1, &[100, 50, 25, 200])
        .expect("texture")
        .with_tint(Color::rgba(255, 128, 255, 128));

    assert_eq!(texture.tint(), Some(Color::rgba(255, 128, 255, 128)));
    assert_eq!(texture.color_at(0, 0), Some(Color::rgba(100, 25, 25, 100)));
    assert_eq!(&*texture.rgba().expect("rgba"), &[100, 50, 25, 200]);
}

#[test]
fn tint_can_be_cleared() {
    let texture = Texture::from_rgba(1, 1, &[100, 50, 25, 200])
        .expect("texture")
        .with_tint(Color::WHITE)
        .without_tint();

    assert_eq!(texture.tint(), None);
    assert_eq!(texture.color_at(0, 0), Some(Color::rgba(100, 50, 25, 200)));
}

#[test]
fn invalid_png_is_rejected() {
    assert!(matches!(
        Texture::from_png(b"not a png"),
        Err(TextureError::Png(_))
    ));
}

#[test]
fn invalid_rgba_is_rejected() {
    assert!(matches!(
        Texture::from_rgba(2, 2, &[0; 3]),
        Err(TextureError::InvalidRgba)
    ));
    assert!(matches!(
        Texture::from_rgba(0, 1, &[]),
        Err(TextureError::InvalidRgba)
    ));
}

#[test]
fn out_of_bounds_pixel_is_none() {
    let texture = Texture::from_rgba(1, 1, &[1, 2, 3, 4]).expect("texture");

    assert_eq!(texture.color_at(1, 0), None);
    assert_eq!(texture.color_at(0, 1), None);
}

#[test]
fn update_region_changes_only_the_given_pixels_and_reports_one_dirty_rect() {
    let texture = Texture::from_rgba(4, 3, &[0; 48]).expect("texture");
    let before = texture.snapshot().revision;

    texture
        .update_region(
            TextureRegion::new(1, 1, 2, 2),
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        )
        .expect("update region");
    texture
        .update_region(
            TextureRegion::new(2, 0, 1, 2),
            &[20, 21, 22, 23, 24, 25, 26, 27],
        )
        .expect("update region");

    assert_eq!(texture.snapshot().revision, before.next().next());
    assert_eq!(texture.color_at(1, 1), Some(Color::rgba(1, 2, 3, 4)));
    assert_eq!(texture.color_at(2, 0), Some(Color::rgba(20, 21, 22, 23)));
    assert_eq!(texture.color_at(0, 0), Some(Color::rgba(0, 0, 0, 0)));
    assert_eq!(texture.color_at(3, 2), Some(Color::rgba(0, 0, 0, 0)));

    let (revision, region, pixels) = texture.take_dirty().expect("dirty region");
    assert_eq!(revision, texture.snapshot().revision);
    assert_eq!(region, TextureRegion::new(1, 0, 2, 3));
    assert_eq!(pixels.len(), 24);
    assert_eq!(&pixels[4..8], &[20, 21, 22, 23]);
    assert_eq!(&pixels[8..16], &[1, 2, 3, 4, 24, 25, 26, 27]);
    assert_eq!(&pixels[16..24], &[9, 10, 11, 12, 13, 14, 15, 16]);
    assert!(texture.take_dirty().is_none());
}

#[test]
fn update_region_rejects_out_of_bounds_and_external_textures() {
    let texture = Texture::from_rgba(2, 2, &[0; 16]).expect("texture");
    assert!(matches!(
        texture.update_region(TextureRegion::new(1, 1, 2, 1), &[0; 8]),
        Err(TextureError::InvalidRgba)
    ));
    assert!(matches!(
        texture.update_region(TextureRegion::new(0, 0, 1, 1), &[0; 3]),
        Err(TextureError::InvalidRgba)
    ));
    assert_eq!(
        texture.snapshot().revision,
        Texture::from_rgba(2, 2, &[0; 16])
            .unwrap()
            .snapshot()
            .revision
    );

    let external = Texture::from_external(1, 1, Rc::new(External)).expect("external texture");
    assert!(matches!(
        external.update_region(TextureRegion::new(0, 0, 1, 1), &[0; 4]),
        Err(TextureError::ExternalSource)
    ));
    assert!(external.take_dirty().is_none());
}
