// Deterministic hashing, RNG and gradient noise (no external deps).

#[inline]
pub fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}

#[inline]
pub fn hash2(x: i32, z: i32, seed: u32) -> u32 {
    let h = (x as u32).wrapping_mul(0x27d4eb2d)
        ^ (z as u32).wrapping_mul(0x165667b1)
        ^ seed.wrapping_mul(0x9e3779b9);
    hash_u32(h ^ 0xa511e9b3)
}

#[inline]
pub fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let h = (x as u32).wrapping_mul(0x27d4eb2d)
        ^ (y as u32).wrapping_mul(0x85ebca6b)
        ^ (z as u32).wrapping_mul(0x165667b1)
        ^ seed.wrapping_mul(0x9e3779b9);
    hash_u32(h ^ 0x3c6ef372)
}

/// Uniform float in [0, 1).
#[inline]
pub fn frand(h: u32) -> f32 {
    (h >> 8) as f32 / 16777216.0
}

/// Uniform float in [a, b).
#[inline]
pub fn frange(h: u32, a: f32, b: f32) -> f32 {
    a + (b - a) * frand(h)
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9e3779b97f4a7c15) | 1)
    }
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545F4914F6CDD1D) >> 32) as u32
    }
    #[inline]
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16777216.0
    }
    #[inline]
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f32()
    }
    #[inline]
    pub fn int(&mut self, n: i32) -> i32 {
        (self.next_u32() % n.max(1) as u32) as i32
    }
}

const GRAD2: [[f32; 2]; 16] = [
    [1.0, 0.0], [0.9808, 0.1951], [0.9239, 0.3827], [0.8315, 0.5556],
    [0.7071, 0.7071], [0.5556, 0.8315], [0.3827, 0.9239], [0.1951, 0.9808],
    [-1.0, 0.0], [-0.9808, -0.1951], [-0.9239, -0.3827], [-0.8315, -0.5556],
    [-0.7071, -0.7071], [-0.5556, -0.8315], [-0.3827, -0.9239], [-0.1951, -0.9808],
];

const GRAD3: [[f32; 3]; 16] = [
    [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0], [1.0, -1.0, 0.0], [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0], [-1.0, 0.0, 1.0], [1.0, 0.0, -1.0], [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0], [0.0, -1.0, 1.0], [0.0, 1.0, -1.0], [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0], [0.0, -1.0, 1.0], [0.0, -1.0, -1.0],
];

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 2D gradient noise in roughly [-1, 1].
pub fn perlin2(x: f32, z: f32, seed: u32) -> f32 {
    let xi = x.floor();
    let zi = z.floor();
    let fx = x - xi;
    let fz = z - zi;
    let ix = xi as i32;
    let iz = zi as i32;
    let g = |dx: f32, dz: f32, hx: i32, hz: i32| -> f32 {
        let gr = GRAD2[(hash2(hx, hz, seed) & 15) as usize];
        gr[0] * dx + gr[1] * dz
    };
    let u = fade(fx);
    let v = fade(fz);
    let n00 = g(fx, fz, ix, iz);
    let n10 = g(fx - 1.0, fz, ix + 1, iz);
    let n01 = g(fx, fz - 1.0, ix, iz + 1);
    let n11 = g(fx - 1.0, fz - 1.0, ix + 1, iz + 1);
    // 2D gradient noise range is about +-0.7; scale for a usable [-1,1]
    lerp(lerp(n00, n10, u), lerp(n01, n11, u), v) * 1.42
}

/// 3D gradient noise in roughly [-1, 1].
pub fn perlin3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let xi = x.floor();
    let yi = y.floor();
    let zi = z.floor();
    let fx = x - xi;
    let fy = y - yi;
    let fz = z - zi;
    let ix = xi as i32;
    let iy = yi as i32;
    let iz = zi as i32;
    let g = |dx: f32, dy: f32, dz: f32, hx: i32, hy: i32, hz: i32| -> f32 {
        let gr = GRAD3[(hash3(hx, hy, hz, seed) & 15) as usize];
        gr[0] * dx + gr[1] * dy + gr[2] * dz
    };
    let u = fade(fx);
    let v = fade(fy);
    let w = fade(fz);
    let n000 = g(fx, fy, fz, ix, iy, iz);
    let n100 = g(fx - 1.0, fy, fz, ix + 1, iy, iz);
    let n010 = g(fx, fy - 1.0, fz, ix, iy + 1, iz);
    let n110 = g(fx - 1.0, fy - 1.0, fz, ix + 1, iy + 1, iz);
    let n001 = g(fx, fy, fz - 1.0, ix, iy, iz + 1);
    let n101 = g(fx - 1.0, fy, fz - 1.0, ix + 1, iy, iz + 1);
    let n011 = g(fx, fy - 1.0, fz - 1.0, ix, iy + 1, iz + 1);
    let n111 = g(fx - 1.0, fy - 1.0, fz - 1.0, ix + 1, iy + 1, iz + 1);
    let x00 = lerp(n000, n100, u);
    let x10 = lerp(n010, n110, u);
    let x01 = lerp(n001, n101, u);
    let x11 = lerp(n011, n111, u);
    lerp(lerp(x00, x10, v), lerp(x01, x11, v), w) * 1.15
}

pub fn fbm2(x: f32, z: f32, octaves: u32, seed: u32) -> f32 {
    let mut amp = 1.0;
    let mut freq = 1.0;
    let mut sum = 0.0;
    let mut norm = 0.0;
    for i in 0..octaves {
        sum += amp * perlin2(x * freq, z * freq, seed.wrapping_add(i * 1013));
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

pub fn fbm3(x: f32, y: f32, z: f32, octaves: u32, seed: u32) -> f32 {
    let mut amp = 1.0;
    let mut freq = 1.0;
    let mut sum = 0.0;
    let mut norm = 0.0;
    for i in 0..octaves {
        sum += amp * perlin3(x * freq, y * freq, z * freq, seed.wrapping_add(i * 1013));
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}
