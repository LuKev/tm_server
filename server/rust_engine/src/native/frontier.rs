//! Offline value correction on an existing position network. No action logits.
const FULL: usize = 1 + 308 + 256 + 256;
const LATE: usize = 1 + 256;
const HIDDEN: usize = 32;

pub struct Head {
    width: usize,
    linear: bool,
    weights: Vec<f32>,
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

impl Head {
    /// Bind to the exact frozen checkpoint, including its feature convention.
    pub fn decode(bytes: &[u8], frame: [u8; 32]) -> Result<Self, String> {
        if bytes.len() < 42 || &bytes[..8] != b"TMFL0001" || bytes[8..40] != frame || bytes[41] != 2
        {
            return Err("invalid frontier version, frame or ensemble size".into());
        }
        let (width, linear) = match bytes[40] {
            0 => (FULL, true),
            1 => (LATE, false),
            2 => (FULL, false),
            _ => return Err("unknown frontier architecture".into()),
        };
        let params = if linear {
            width + 1
        } else {
            (width + 2) * HIDDEN + 1
        };
        if bytes.len() != 42 + 2 * 4 * params {
            return Err("invalid frontier length".into());
        }
        let weights: Vec<_> = bytes[42..]
            .chunks_exact(4)
            .map(|chunk| f32::from_le_bytes(chunk.try_into().unwrap()))
            .collect();
        if !weights.iter().all(|v| v.is_finite()) {
            return Err("invalid frontier weights".into());
        }
        Ok(Self {
            width,
            linear,
            weights,
        })
    }

    fn member(&self, x: &[f32], w: &[f32]) -> f32 {
        if self.linear {
            return dot(x, &w[..self.width]) + w[self.width];
        }
        let (matrix, t) = w.split_at(HIDDEN * self.width);
        let (bias, t) = t.split_at(HIDDEN);
        let mut h: [f32; HIDDEN] = bias.try_into().unwrap();
        #[cfg(any(target_os = "macos", all(target_os = "linux", feature = "openblas")))]
        crate::network::accelerate::gemm(
            (x, false),
            (matrix, true),
            [1, HIDDEN, self.width],
            &mut h,
            1.,
        );
        #[cfg(not(any(target_os = "macos", all(target_os = "linux", feature = "openblas"))))]
        for (v, row) in h.iter_mut().zip(matrix.chunks_exact(self.width)) {
            *v += dot(x, row);
        }
        dot(&h.map(f32::tanh), &t[..HIDDEN]) + t[HIDDEN]
    }

    /// Signed game points from the decision owner's perspective. Caller
    /// supplies exact terminal outcomes without running the neural network.
    pub fn score(
        &self,
        logit: f32,
        inputs: &[f32],
        first: &[f32],
        second: &[f32],
    ) -> Result<f32, String> {
        if (inputs.len(), first.len(), second.len()) != (308, 256, 256) || !logit.is_finite() {
            return Err("invalid frontier inputs".into());
        }
        let mut x = [0.; FULL];
        x[0] = logit;
        if self.width == FULL {
            x[1..309].copy_from_slice(inputs);
            x[309..565].copy_from_slice(first);
        }
        x[self.width - 256..self.width].copy_from_slice(second);
        let (a, b) = self.weights.split_at(self.weights.len() / 2);
        let one = |w| logit + self.member(&x[..self.width], w);
        let (l, r) = (one(a), one(b));
        if !l.is_finite() || !r.is_finite() {
            return Err("non-finite frontier score".into());
        }
        Ok((l.tanh() + r.tanh()) * 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binds_frame_and_preserves_zero_residual() {
        let mut b = b"TMFL0001".to_vec();
        b.extend([4; 32]);
        b.extend([0, 2]);
        b.resize(42 + 2 * 4 * (FULL + 1), 0);
        assert!(Head::decode(&b, [5; 32]).is_err());
        let h = Head::decode(&b, [4; 32]).unwrap();
        let score = |h: &Head| h.score(0.3, &[0.; 308], &[0.; 256], &[1.; 256]).unwrap();
        assert_eq!(score(&h), 0.3f32.tanh());
        let last = 42 + 4 * (FULL - 1);
        b[last..last + 4].copy_from_slice(&0.5f32.to_le_bytes());
        let h = Head::decode(&b, [4; 32]).unwrap();
        assert!((score(&h) - (0.8f32.tanh() + 0.3f32.tanh()) / 2.).abs() < 1e-6);
        b[last..last + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(Head::decode(&b, [4; 32]).is_err());
        b.pop();
        assert!(Head::decode(&b, [4; 32]).is_err());
    }
}
