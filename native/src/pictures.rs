//! Pictures read from files. Only what is drawn is kept, and only while it is drawn: `img(path)` would
//! hold every image of every animation, at its full size, until the app quits.

use gpui_kit::*;
use image::{DynamicImage, Frame, ImageDecoder, ImageReader, RgbaImage};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::Arc;

/// The state of the element that shows it: it goes when the element does.
struct Picture {
    path: Arc<Path>,
    shown: Option<Result<Arc<RenderImage>, ImageCacheError>>,
    /// The size of the file's, once known.
    own: (u32, u32),
    /// How many times it was halved, to come close to the size it is drawn at.
    halved: u32,
    reading: Task<()>,
}

/// The picture of a file, for a place of this size in points; at its own size without one.
/// Two of the same file need a parent of their own, with an id.
pub fn picture(path: impl AsRef<Path>, room: Option<(f32, f32)>) -> Img {
    let path: Arc<Path> = path.as_ref().into();
    img(move |window: &mut Window, cx: &mut App| {
        let sharp = window.scale_factor();
        let room = room.map(|(w, h)| (w * sharp, h * sharp));
        let held = window.use_keyed_state(ElementId::Path(path.clone()), cx, |_, cx| Picture::new(path.clone(), room, cx));
        let p = held.read(cx);
        if halvings(p.own, room) < p.halved {
            held.update(cx, |p, cx| p.read(room, cx));
        }
        held.read(cx).shown.clone()
    })
}

impl Picture {
    fn new(path: Arc<Path>, room: Option<(f32, f32)>, cx: &mut Context<Self>) -> Self {
        cx.on_release(|p, cx| p.show(None, cx)).detach();
        let mut p = Self { path, shown: None, own: (0, 0), halved: 0, reading: Task::ready(()) };
        p.read(room, cx);
        p
    }

    /// What is shown stays until the new one is there.
    fn read(&mut self, room: Option<(f32, f32)>, cx: &mut Context<Self>) {
        self.halved = halvings(self.own, room);
        let path = self.path.clone();
        // For drawings (SVG): nothing is done until it is waited for.
        let drawing = ImageAssetLoader::load(Resource::Path(path.clone()), cx);
        let found = cx.background_executor().spawn(async move {
            match decode(&path, room)? {
                Some((pixels, own)) => Ok((Arc::new(RenderImage::new(vec![Frame::new(pixels)])), own)),
                None => drawing.await.map(|p| (p, (0, 0))),
            }
        });
        self.reading = cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |p, cx| {
                if let Ok((_, own)) = &found {
                    p.own = *own;
                    p.halved = halvings(p.own, room);
                }
                p.show(Some(found.map(|(picture, _)| picture)), cx);
                cx.notify();
            });
        });
    }

    fn show(&mut self, picture: Option<Result<Arc<RenderImage>, ImageCacheError>>, cx: &mut App) {
        if let Some(Ok(old)) = std::mem::replace(&mut self.shown, picture) {
            cx.drop_image(old, None);
        }
    }
}

/// How many times a picture can be halved and still fill its place, in pixels.
fn halvings(own: (u32, u32), room: Option<(f32, f32)>) -> u32 {
    let Some((w, h)) = room else { return 0 };
    let spare = (own.0 as f32 / w.max(1.)).min(own.1 as f32 / h.max(1.));
    if spare >= 2. { spare.log2() as u32 } else { 0 }
}

/// The pixels to draw, and the size the file's picture has. An animation gives its first image, the
/// others are not even read. None: not a picture made of pixels.
fn decode(path: &Path, room: Option<(f32, f32)>) -> Result<Option<(RgbaImage, (u32, u32))>, ImageCacheError> {
    // Opening a pipe could wait for ever.
    if !std::fs::metadata(path)?.is_file() {
        return Err(ImageCacheError::Asset("not a file".into()));
    }
    let file = ImageReader::new(BufReader::new(File::open(path)?)).with_guessed_format()?;
    if file.format().is_none() {
        return Ok(None);
    }
    let mut decoder = file.into_decoder()?;
    let turned = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(turned);
    let own = (picture.width(), picture.height());
    let halved = halvings(own, room);
    if halved > 0 {
        picture = picture.thumbnail_exact(own.0 >> halved, own.1 >> halved);
    }
    let mut pixels = picture.into_rgba8();
    pixels.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Ok(Some((pixels, own)))
}

#[cfg(test)]
mod tests {
    use super::{decode, halvings};
    use image::codecs::gif::GifEncoder;
    use image::{Frame, Rgba, RgbaImage};
    use std::path::PathBuf;

    fn file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("bh-pictures-{}-{name}", std::process::id()))
    }

    #[test]
    fn a_picture_is_halved_while_it_still_fills_its_place() {
        assert_eq!(halvings((1000, 800), None), 0);
        assert_eq!(halvings((1000, 800), Some((1000., 800.))), 0);
        assert_eq!(halvings((1000, 800), Some((501., 401.))), 0);
        assert_eq!(halvings((1000, 800), Some((500., 400.))), 1);
        assert_eq!(halvings((4032, 3024), Some((48., 48.))), 5);
        // The narrow side has to fill it too.
        assert_eq!(halvings((4000, 100), Some((48., 48.))), 1);
        // Not known yet.
        assert_eq!(halvings((0, 0), Some((48., 48.))), 0);
    }

    #[test]
    fn an_animation_gives_one_image() {
        let path = file("anim.gif");
        let mut out = GifEncoder::new(std::fs::File::create(&path).unwrap());
        out.encode_frames((0..30).map(|n| Frame::new(RgbaImage::from_pixel(64, 48, Rgba([200, n * 8, 0, 255]))))).unwrap();
        drop(out);
        let (pixels, own) = decode(&path, None).unwrap().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((pixels.dimensions(), own), ((64, 48), (64, 48)));
        // Its first, blue before red as the window wants it.
        let [b, g, r, a] = pixels.get_pixel(10, 10).0;
        assert!(r > 180 && g < 20 && b < 20 && a == 255, "{b} {g} {r} {a}");
    }

    #[test]
    fn a_big_picture_is_kept_at_the_size_it_is_drawn_at() {
        let path = file("big.png");
        RgbaImage::from_pixel(1600, 900, Rgba([10, 20, 30, 255])).save(&path).unwrap();
        let (small, own) = decode(&path, Some((300., 160.))).unwrap().unwrap();
        let (whole, _) = decode(&path, None).unwrap().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((small.dimensions(), own, whole.dimensions()), ((400, 225), (1600, 900), (1600, 900)));
        assert_eq!(small.get_pixel(5, 5).0, [30, 20, 10, 255]);
    }

    #[test]
    fn drawings_and_what_is_not_a_file_are_told_apart() {
        let path = file("drawing.svg");
        std::fs::write(&path, "<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'/>").unwrap();
        assert!(decode(&path, None).unwrap().is_none());
        std::fs::remove_file(&path).unwrap();
        assert!(decode(&path, None).is_err());
        assert!(decode(&std::env::temp_dir(), None).is_err());
    }
}
