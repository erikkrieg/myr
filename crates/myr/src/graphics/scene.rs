use super::{Canvas, Image, Rgb};

/// Orthographic camera. X points right, Y toward the bottom of the image,
/// and Z up from the ground. Angles are in radians.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    origin: [f32; 2],
    scale: f32,
    pitch: (f32, f32),
    yaw: (f32, f32),
}

impl Camera {
    /// Position the world origin in pixels. A tilt of zero looks straight down.
    /// Positive tilt brings the near (+Y) faces into view.
    pub fn new(origin: [f32; 2], pixels_per_unit: f32, tilt: f32) -> Self {
        Self {
            origin,
            scale: pixels_per_unit,
            pitch: tilt.sin_cos(),
            yaw: (0.0, 1.0),
        }
    }

    /// Rotate the scene around its vertical axis before applying the tilt.
    pub fn with_yaw(mut self, angle: f32) -> Self {
        self.yaw = angle.sin_cos();
        self
    }

    /// Project a point to pixel X, pixel Y and depth. Larger depth is closer.
    pub fn project(self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let (s, c) = self.yaw;
        let forward = x * s + y * c;
        let (sin, cos) = self.pitch;
        [
            self.origin[0] + self.scale * (x * c - y * s),
            self.origin[1] + self.scale * (forward * cos - z * sin),
            forward * sin + z * cos,
        ]
    }
}

/// A software-rendered scene with opaque, flat-colored faces and a depth buffer.
/// Equal depths favor the later draw. Use the same camera to place 2D labels.
///
/// ```
/// use myr::graphics::{Camera, Canvas, Scene};
/// let camera = Camera::new([32.0, 32.0], 12.0, 0.6).with_yaw(0.4);
/// let canvas = Canvas::new(64, 64, [28, 26, 36]).unwrap();
/// let mut scene = Scene::new(canvas, camera).unwrap();
/// scene.cuboid([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0],
///              [[42, 70, 88], [61, 100, 120], [92, 159, 182]]);
/// let image = scene.into_image();
/// ```
#[derive(Clone)]
pub struct Scene {
    canvas: Canvas,
    camera: Camera,
    origin: [u32; 2],
    depth: Vec<f32>,
}

impl Scene {
    /// Use the canvas as a backdrop. Returns `None` if depth storage is unavailable.
    pub fn new(canvas: Canvas, camera: Camera) -> Option<Self> {
        Self::region(canvas, camera, [0, 0])
    }

    /// Render just the rectangle starting at `[x, y]` in the full camera image.
    /// The canvas determines its size. Project and sample in full-image coordinates
    /// so neighboring regions agree exactly on depth and pixel boundaries.
    /// Returns `None` if the rectangle overflows or depth storage is unavailable.
    pub fn region(canvas: Canvas, camera: Camera, origin: [u32; 2]) -> Option<Self> {
        let [width, height] = canvas.size();
        origin[0].checked_add(width)?;
        origin[1].checked_add(height)?;
        let mut depth = Vec::new();
        depth.try_reserve_exact(canvas.pixels.len()).ok()?;
        depth.resize(canvas.pixels.len(), f32::NEG_INFINITY);
        Some(Self {
            canvas,
            camera,
            origin,
            depth,
        })
    }

    /// Draw a triangle from world coordinates. Either winding is accepted.
    pub fn triangle(&mut self, points: [[f32; 3]; 3], color: Rgb) {
        self.raster(points.map(|p| self.camera.project(p)), color);
    }

    /// Draw a convex quadrilateral in perimeter order.
    pub fn quad(&mut self, points: [[f32; 3]; 4], color: Rgb) {
        let [a, b, c, d] = points.map(|p| self.camera.project(p));
        // Axis-aligned shelves and walls only need one depth calculation per row.
        if a[0] == d[0] && b[0] == c[0] && a[1..] == b[1..] && d[1..] == c[1..] {
            self.panel(a, c, color);
        } else {
            self.raster([a, b, c], color);
            self.raster([a, c, d], color);
        }
    }

    /// Draw a solid box between opposite corners. The three colors correspond
    /// to faces perpendicular to the X, Y and Z axes respectively.
    pub fn cuboid(&mut self, min: [f32; 3], max: [f32; 3], colors: [Rgb; 3]) {
        let [x, y, z] = min;
        let [r, f, t] = max;
        if !(r > x && f > y && t > z) {
            return;
        }
        let (s, c) = self.camera.yaw;
        let (sin, cos) = self.camera.pitch;
        let side = if s * sin > 0.0 { r } else { x };
        let front = if c * sin > 0.0 { f } else { y };
        let top = if cos > 0.0 { t } else { z };
        if s * sin != 0.0 {
            self.quad(
                [[side, y, t], [side, f, t], [side, f, z], [side, y, z]],
                colors[0],
            );
        }
        if c * sin != 0.0 {
            self.quad(
                [[x, front, t], [r, front, t], [r, front, z], [x, front, z]],
                colors[1],
            );
        }
        self.quad(
            [[x, y, top], [r, y, top], [r, f, top], [x, f, top]],
            colors[2],
        );
    }

    fn panel(&mut self, a: [f32; 3], b: [f32; 3], color: Rgb) {
        let [width, height] = self.canvas.size();
        let xs = span(a[0].min(b[0]), a[0].max(b[0]), self.origin[0], width);
        let ys = span(a[1].min(b[1]), a[1].max(b[1]), self.origin[1], height);
        if xs.is_empty() || ys.is_empty() {
            return;
        }
        let slope = (b[2] - a[2]) / (b[1] - a[1]);
        for y in ys {
            let z = a[2] + slope * ((self.origin[1] + y as u32) as f32 + 0.5 - a[1]);
            let start = y * width as usize;
            let row = start + xs.start..start + xs.end;
            for (depth, pixel) in self.depth[row.clone()]
                .iter_mut()
                .zip(&mut self.canvas.pixels[row])
            {
                if z >= *depth {
                    *depth = z;
                    *pixel = color;
                }
            }
        }
    }

    fn raster(&mut self, [a, b, c]: [[f32; 3]; 3], color: Rgb) {
        let (bx, by) = (b[0] - a[0], b[1] - a[1]);
        let (cx, cy) = (c[0] - a[0], c[1] - a[1]);
        let area = bx * cy - by * cx;
        if area.abs() < f32::EPSILON || !area.is_finite() {
            return;
        }
        let [width, height] = self.canvas.size();
        let extent = |i: usize, n| {
            span(
                a[i].min(b[i]).min(c[i]),
                a[i].max(b[i]).max(c[i]),
                self.origin[i],
                n,
            )
        };
        let xs = extent(0, width);
        if xs.is_empty() {
            return;
        }
        for y in extent(1, height) {
            let dy = (self.origin[1] + y as u32) as f32 + 0.5 - a[1];
            for x in xs.clone() {
                let dx = (self.origin[0] + x as u32) as f32 + 0.5 - a[0];
                let v = (dx * cy - dy * cx) / area;
                let w = (dy * bx - dx * by) / area;
                if v < -1e-6 || w < -1e-6 || v + w > 1.000001 {
                    continue;
                }
                let z = a[2] + v * (b[2] - a[2]) + w * (c[2] - a[2]);
                let index = y * width as usize + x;
                if z >= self.depth[index] {
                    self.depth[index] = z;
                    self.canvas.pixels[index] = color;
                }
            }
        }
    }

    /// Finish 3D drawing and take the canvas, for example to add a 2D overlay.
    pub fn into_canvas(self) -> Canvas {
        self.canvas
    }

    /// Finish the frame for display.
    pub fn into_image(self) -> Image {
        self.canvas.into_image()
    }
}

// A pixel belongs to the interval containing its center.
fn span(start: f32, end: f32, origin: u32, limit: u32) -> std::ops::Range<usize> {
    let boundary = |v: f32| ((v - 0.5).ceil() as u32).saturating_sub(origin).min(limit) as usize;
    boundary(start)..boundary(end)
}

#[cfg(test)]
mod tests {
    use super::*;
    const RED: Rgb = [255, 0, 0];
    const BLUE: Rgb = [0, 0, 255];
    const GREEN: Rgb = [0, 255, 0];

    #[test]
    fn regions_match_full_frames_across_pixel_boundaries_and_depth_ties() {
        let paint = |yaw, origin, w, h| {
            let camera = Camera::new([42.75, 40.125], 13.9, 0.52).with_yaw(yaw);
            let mut scene =
                Scene::region(Canvas::new(w, h, [0; 3]).unwrap(), camera, origin).unwrap();
            scene.cuboid([-2., -2., -1.], [2., 1., 1.], [RED, GREEN, BLUE]);
            scene.triangle([[-3., 1., 0.], [1., -3., 2.], [1.25, 4., 0.]], RED);
            scene.quad(
                [[-1., -1., 1.], [1., -1., 1.], [1., 1., 1.], [-1., 1., 1.]],
                GREEN,
            );
            scene.into_canvas()
        };
        for yaw in [0., 0.6] {
            let full = paint(yaw, [0, 0], 100, 80);
            for [x, y] in [[0, 0], [19, 22], [46, 33], [79, 61]] {
                let patch = paint(yaw, [x, y], 21, 19);
                for j in 0..19 {
                    for i in 0..21 {
                        assert_eq!(patch.pixel(i, j), full.pixel(x as i32 + i, y as i32 + j));
                    }
                }
            }
        }
        assert!(
            Scene::region(
                Canvas::new(2, 1, BLUE).unwrap(),
                Camera::new([0., 0.], 1., 0.),
                [u32::MAX, 0]
            )
            .is_none()
        );
    }

    #[test]
    fn camera_and_depth_agree_for_slopes_clipped_boxes_and_overlays() {
        let camera = Camera::new([0., 0.], 1., 0.);
        assert_eq!(camera.project([3., 2., 1.]), [3., 2., 1.]);
        let mut scene = Scene::new(Canvas::new(8, 8, [0; 3]).unwrap(), camera).unwrap();
        scene.triangle([[0., 0., 2.], [0., 8., 2.], [8., 0., -2.]], BLUE);
        scene.cuboid([-2., -1., -1.], [9., 8., 0.], [RED; 3]);
        scene.triangle([[1., 1., 1.]; 3], GREEN);
        let mut result = scene.into_canvas();
        assert_eq!(result.pixel(0, 0), Some(BLUE));
        assert_eq!(result.pixel(5, 1), Some(RED));
        assert_eq!(result.pixel(7, 7), Some(RED));
        result.line([1, 1], [2, 2], GREEN);
        assert_eq!(result.pixel(1, 1), Some(GREEN));
    }

    #[test]
    fn tilted_cube_shows_lit_top_and_front_with_no_gap() {
        let camera = Camera::new([1., 4.], 4., std::f32::consts::FRAC_PI_4);
        let mut scene = Scene::new(Canvas::new(6, 8, [0; 3]).unwrap(), camera).unwrap();
        scene.cuboid([0.; 3], [1.; 3], [GREEN, BLUE, RED]);
        let result = scene.into_canvas();
        for x in 1..5 {
            for y in 1..4 {
                assert_eq!(result.pixel(x, y), Some(RED));
            }
            for y in 4..7 {
                assert_eq!(result.pixel(x, y), Some(BLUE));
            }
        }
        assert_eq!(result.pixel(0, 1), Some([0; 3]));
    }

    #[test]
    fn rotated_boxes_draw_the_nearest_faces_regardless_of_submission_order() {
        let camera = Camera::new([9., 8.], 5., 0.6).with_yaw(0.7);
        let draw = |reverse| {
            let mut scene = Scene::new(Canvas::new(18, 16, [0; 3]).unwrap(), camera).unwrap();
            let mut boxes = [
                ([-1., -1., -1.], [1., 1., 0.], [RED; 3]),
                ([-0.8, -0.8, 0.], [0.8, 0.8, 1.], [GREEN, BLUE, [240; 3]]),
            ];
            if reverse {
                boxes.reverse();
            }
            for (p, q, color) in boxes {
                scene.cuboid(p, q, color);
            }
            scene.into_canvas().pixels
        };
        let pixels = draw(false);
        assert_eq!(pixels, draw(true));
        assert!(pixels.contains(&GREEN) && pixels.contains(&BLUE) && pixels.contains(&[240; 3]));
    }
}
