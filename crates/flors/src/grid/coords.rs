//! Offset and rotation between model and real-world coordinates, and the sums FloPy uses.
//!
//! Every formula keeps FloPy's operation order, so coordinates match FloPy bit for bit and
//! points on cell edges fall in the same cell.

/// Where a grid sits in the world: lower-left offset and rotation in degrees (counterclockwise).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Georef {
    pub xoff: f64,
    pub yoff: f64,
    pub angrot: f64,
}

impl Georef {
    /// A grid placed at `(xoff, yoff)` and turned `angrot` degrees about that corner.
    pub fn new(xoff: f64, yoff: f64, angrot: f64) -> Self {
        Georef { xoff, yoff, angrot }
    }

    /// Rotation in radians, computed as FloPy does (`angrot * pi / 180`).
    pub fn angrot_radians(&self) -> f64 {
        self.angrot * std::f64::consts::PI / 180.0
    }

    /// True when any of offset or rotation is set (FloPy `_has_ref_coordinates`).
    pub fn is_set(&self) -> bool {
        self.xoff != 0.0 || self.yoff != 0.0 || self.angrot != 0.0
    }

    /// Model coordinates to real-world coordinates (FloPy `Grid.get_coords`).
    pub fn to_world(&self, x: f64, y: f64) -> (f64, f64) {
        rotate(
            x + self.xoff,
            y + self.yoff,
            self.xoff,
            self.yoff,
            self.angrot_radians(),
        )
    }

    /// Real-world coordinates to model coordinates (FloPy `Grid.get_local_coords`).
    pub fn to_local(&self, x: f64, y: f64) -> (f64, f64) {
        let (xr, yr) = rotate(x, y, self.xoff, self.yoff, -self.angrot_radians());
        (xr - self.xoff, yr - self.yoff)
    }
}

/// Rotate `(x, y)` about `(xoff, yoff)` (FloPy `utils.geometry.rotate`).
pub fn rotate(x: f64, y: f64, xoff: f64, yoff: f64, a: f64) -> (f64, f64) {
    let (c, s) = (a.cos(), a.sin());
    (
        xoff + c * (x - xoff) - s * (y - yoff),
        yoff + s * (x - xoff) + c * (y - yoff),
    )
}

/// NumPy's pairwise summation (`np.add.reduce` on float64), so totals such as the grid
/// length along y round exactly as in FloPy.
pub fn pairwise_sum(a: &[f64]) -> f64 {
    let n = a.len();
    if n < 8 {
        let mut r = 0.0;
        for v in a {
            r += v;
        }
        r
    } else if n <= 128 {
        let mut r = [a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]];
        let mut i = 8;
        while i < n - n % 8 {
            for (j, rj) in r.iter_mut().enumerate() {
                *rj += a[i + j];
            }
            i += 8;
        }
        let mut res = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        for v in &a[i..] {
            res += v;
        }
        res
    } else {
        let mut n2 = n / 2;
        n2 -= n2 % 8;
        pairwise_sum(&a[..n2]) + pairwise_sum(&a[n2..])
    }
}

/// Running sum, the same as `np.add.accumulate`.
pub fn cumsum(a: &[f64]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::with_capacity(a.len());
    for (i, v) in a.iter().enumerate() {
        out.push(if i == 0 { *v } else { out[i - 1] + v });
    }
    out
}

/// Cell area the way FloPy's `Grid.area` computes it: shoelace over the vertices, with the
/// first term pairing the last vertex with the first.
pub fn shoelace(xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len();
    let mut a2 = 0.0;
    for i in 0..n {
        let j = if i == 0 { n - 1 } else { i - 1 };
        a2 += xs[j] * ys[i] - ys[j] * xs[i];
    }
    (a2 / 2.0).abs()
}
