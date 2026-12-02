//! Paint the CSS-aligned tiles of one live WebKit backdrop into its own
//! bitmap. An ordinary viewport-sized crop needs no intermediate canvas.

use skia_safe::{surfaces, Data, EncodedImageFormat, Image, Paint, Rect, SamplingOptions, Surface};

use super::{capture_rect, composited_crop, evaluate, live, CaptureData, CaptureError, Delegate};
use super::{Done, Rc, RefCell, Retained, WKWebView, Weak};

const MAX_TILES: u32 = 16;
const BACKDROP_NAME: &str = "Web backdrop (snapshot)";

#[derive(Clone, Copy)]
pub(super) struct Grid {
    width: u32,
    height: u32,
    step_x: u32,
    step_y: u32,
}

impl Grid {
    pub(super) fn from_wire(wire: &str) -> Result<Self, CaptureError> {
        let [width, height, step_x, step_y] =
            serde_json::from_str::<[u32; 4]>(wire).map_err(|_| CaptureError::WebKit)?;
        if width < 80
            || height < 80
            || width > 16_000
            || height > 16_000
            || u64::from(width) * u64::from(height) > 16_000_000
            || !(1..=width).contains(&step_x)
            || !(1..=height).contains(&step_y)
        {
            return Err(CaptureError::NoContent);
        }
        let grid = Self {
            width,
            height,
            step_x,
            step_y,
        };
        if grid.count() > MAX_TILES {
            return Err(CaptureError::TooLarge);
        }
        Ok(grid)
    }

    fn count(self) -> u32 {
        self.width.div_ceil(self.step_x) * self.height.div_ceil(self.step_y)
    }

    fn tile(self, index: u32) -> (u32, u32, u32, u32) {
        let columns = self.width.div_ceil(self.step_x);
        let x = (index % columns) * self.step_x;
        let y = (index / columns) * self.step_y;
        (
            x,
            y,
            self.step_x.min(self.width - x),
            self.step_y.min(self.height - y),
        )
    }

    fn verify(self, wire: &str, index: u32) -> Result<(), CaptureError> {
        let [x, y, w, h] =
            serde_json::from_str::<[f64; 4]>(wire).map_err(|_| CaptureError::WebKit)?;
        let (_, _, expected_w, expected_h) = self.tile(index);
        if x < -0.5 || y < -0.5 || w != f64::from(expected_w) || h != f64::from(expected_h) {
            return Err(CaptureError::NoContent);
        }
        Ok(())
    }

    fn surface(self) -> Option<Surface> {
        let mut surface = surfaces::raster_n32_premul((self.width as i32, self.height as i32))?;
        surface.canvas().clear(skia_safe::Color::TRANSPARENT);
        Some(surface)
    }
}

struct TileCapture {
    owner: Weak<Delegate>,
    web: Retained<WKWebView>,
    epoch: u64,
    slot: u64,
    grid: Grid,
    surface: RefCell<Option<Surface>>,
    done: Done,
}

pub(super) fn capture(
    owner: Weak<Delegate>,
    web: Retained<WKWebView>,
    epoch: u64,
    slot: u64,
    grid: Grid,
    done: Done,
) {
    let surface = if grid.count() > 1 {
        let Some(surface) = grid.surface() else {
            done(Err(CaptureError::TooLarge));
            return;
        };
        Some(surface)
    } else {
        None
    };
    let task = Rc::new(TileCapture {
        owner,
        web,
        epoch,
        slot,
        grid,
        surface: RefCell::new(surface),
        done,
    });
    task.next(0);
}

impl TileCapture {
    fn next(self: &Rc<Self>, index: u32) {
        if live(&self.owner, self.epoch).is_none() {
            (self.done)(Err(CaptureError::NoContent));
            return;
        }
        let script = format!(
            "return await globalThis.__openPencilBackdrop?.tile({},{index});",
            self.slot
        );
        let this = self.clone();
        evaluate(&self.web, &script, true, move |response| {
            if live(&this.owner, this.epoch).is_none() {
                (this.done)(Err(CaptureError::NoContent));
                return;
            }
            // SAFETY: sidebar capability checks this WebKit API.
            let zoom = unsafe { this.web.pageZoom() };
            match response.and_then(|wire| {
                this.grid.verify(&wire, index)?;
                capture_rect(&wire, zoom)
            }) {
                Ok(rect) => {
                    let next = this.clone();
                    composited_crop(
                        &this.web,
                        rect,
                        Rc::new(move |result| next.add(index, result)),
                    );
                }
                Err(error) => (this.done)(Err(error)),
            }
        });
    }

    fn add(self: &Rc<Self>, index: u32, result: Result<CaptureData, CaptureError>) {
        if self.grid.count() == 1 || result.is_err() {
            (self.done)(result);
            return;
        }
        let Ok(CaptureData::Png { bytes, .. }) = result else {
            (self.done)(Err(CaptureError::WebKit));
            return;
        };
        let added = self
            .surface
            .borrow_mut()
            .as_mut()
            .is_some_and(|surface| draw_tile(surface, self.grid, index, &bytes));
        if !added {
            (self.done)(Err(CaptureError::WebKit));
        } else if index + 1 < self.grid.count() {
            self.next(index + 1);
        } else {
            (self.done)(
                self.surface
                    .borrow_mut()
                    .take()
                    .map_or(Err(CaptureError::WebKit), |surface| {
                        finish(surface, self.grid)
                    }),
            );
        }
    }
}

fn finish(mut surface: Surface, grid: Grid) -> Result<CaptureData, CaptureError> {
    let png = surface
        .image_snapshot()
        .encode(None, EncodedImageFormat::PNG, 100)
        .ok_or(CaptureError::WebKit)?;
    Ok(CaptureData::Png {
        bytes: png.as_bytes().to_vec(),
        width: grid.width,
        height: grid.height,
        name: BACKDROP_NAME,
    })
}

fn draw_tile(surface: &mut Surface, grid: Grid, index: u32, bytes: &[u8]) -> bool {
    let Some(image) = Image::from_encoded(Data::new_copy(bytes)) else {
        return false;
    };
    let (x, y, width, height) = grid.tile(index);
    surface.canvas().draw_image_rect_with_sampling_options(
        &image,
        None,
        Rect::from_xywh(x as f32, y as f32, width as f32, height as f32),
        SamplingOptions::new(skia_safe::FilterMode::Linear, skia_safe::MipmapMode::None),
        &Paint::default(),
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_viewport_yields_a_full_tile_and_the_remaining_strip() {
        let grid = Grid::from_wire("[480,680,480,620]").unwrap();
        assert_eq!(grid.count(), 2);
        assert_eq!(grid.tile(0), (0, 0, 480, 620));
        assert_eq!(grid.tile(1), (0, 620, 480, 60));
        assert!(grid.verify("[0,560,480,60]", 1).is_ok());
        assert!(grid.verify("[0,560,480,59]", 1).is_err());
        assert!(Grid::from_wire("[480,680,120,120]").is_err());
    }

    #[test]
    fn replay_real_webkit_tiles_into_the_native_capture_payload() {
        use std::{fs, path::PathBuf};

        let Some(dir) = std::env::var_os("OP_BROWSER_BACKDROP_TILES") else {
            return;
        };
        let dir = PathBuf::from(dir);
        let wire = fs::read_to_string(dir.join("initial.wire")).unwrap();
        let (fonts, snapshot) = wire.split_once('\n').unwrap();
        let mut pending = super::super::Pending::collect(snapshot, fonts.to_owned()).unwrap();
        assert!(!pending.jobs.is_empty(), "expected live backdrop markers");
        while let Some(job) = pending.jobs.pop() {
            let wire =
                fs::read_to_string(dir.join(format!("backdrop-{}.plan.json", job.slot))).unwrap();
            let grid = Grid::from_wire(&wire).unwrap();
            let mut surface = grid.surface().unwrap();
            for index in 0..grid.count() {
                let bytes =
                    fs::read(dir.join(format!("backdrop-{}-{index}.png", job.slot))).unwrap();
                assert!(draw_tile(&mut surface, grid, index, &bytes));
            }
            assert!(pending.replace(&job, &finish(surface, grid).unwrap()));
        }
        let output = pending.fonts + "\n" + &pending.value.to_string();
        fs::write(dir.join("native-tiles.wire"), output).unwrap();
    }
}
