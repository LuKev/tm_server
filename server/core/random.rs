pub struct Random(pub u64);

impl Random {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }

    // Use the interior of the unit interval, including for logarithms.
    pub fn unit(&mut self) -> f64 {
        ((self.next_u64() >> 12) as f64 + 0.5) / ((1u64 << 52) as f64)
    }

    pub fn index(&mut self, upper: usize) -> usize {
        assert!(upper > 0);
        let n = upper as u64;
        let threshold = n.wrapping_neg() % n;
        loop {
            let sample = self.next_u64();
            if sample >= threshold {
                return (sample % n) as usize;
            }
        }
    }

    pub fn log_gamma(&mut self, shape: f64) -> f64 {
        assert!(
            shape.is_finite() && shape > 0.0,
            "gamma shape must be finite and positive"
        );
        if shape < 1.0 {
            return self.log_gamma(shape + 1.0) + self.unit().ln() / shape;
        }
        let d = shape - 1.0 / 3.0;
        let c = 1.0 / (9.0 * d).sqrt();
        loop {
            let normal =
                (-2.0 * self.unit().ln()).sqrt() * (std::f64::consts::TAU * self.unit()).cos();
            let base = 1.0 + c * normal;
            if base <= 0.0 {
                continue;
            }
            let v = base.powi(3);
            if self.unit().ln() < 0.5 * normal * normal + d * (1.0 - v + v.ln()) {
                return d.ln() + v.ln();
            }
        }
    }
}
