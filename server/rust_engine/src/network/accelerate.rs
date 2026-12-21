//! Row-major CBLAS for paired training; macOS also uses it for the hex CNN.

const ROW_MAJOR: i32 = 101;
const NO_TRANS: i32 = 111;
const TRANS: i32 = 112;

// Both backends use the LP64 CBLAS ABI (32-bit dimensions and strides).
#[cfg_attr(target_os = "macos", link(name = "Accelerate", kind = "framework"))]
#[cfg_attr(target_os = "linux", link(name = "openblas"))]
extern "C" {
    fn cblas_sgemm(
        order: i32,
        trans_a: i32,
        trans_b: i32,
        m: i32,
        n: i32,
        k: i32,
        alpha: f32,
        a: *const f32,
        lda: i32,
        b: *const f32,
        ldb: i32,
        beta: f32,
        c: *mut f32,
        ldc: i32,
    );
}

pub(crate) fn gemm(
    a: (&[f32], bool),
    b: (&[f32], bool),
    shape: [usize; 3],
    result: &mut [f32],
    beta: f32,
) {
    let [m, n, k] = shape;
    let (a, at) = a;
    let (b, bt) = b;
    assert_eq!(a.len(), m * k);
    assert_eq!(b.len(), k * n);
    assert_eq!(result.len(), m * n);
    let flag = |trans| if trans { TRANS } else { NO_TRANS };
    // SAFETY: contiguous disjoint row-major buffers with lengths checked above.
    // The Layout limits ensure all dimensions and strides fit a C int.
    unsafe {
        cblas_sgemm(
            ROW_MAJOR,
            flag(at),
            flag(bt),
            m as i32,
            n as i32,
            k as i32,
            1.0,
            a.as_ptr(),
            if at { m } else { k } as i32,
            b.as_ptr(),
            if bt { k } else { n } as i32,
            beta,
            result.as_mut_ptr(),
            n as i32,
        );
    }
}

#[cfg(target_os = "macos")]
struct Columns {
    height: usize,
    width: usize,
    cells: usize,
}

#[cfg(target_os = "macos")]
impl Columns {
    fn valid_rows(&self) -> impl Iterator<Item = (usize, usize, usize, usize)> + '_ {
        super::HEX_OFFSETS.into_iter().flat_map(move |(kr, kc)| {
            let start = 1usize.saturating_sub(kc);
            let len = self.width.min(self.width + 1 - kc) - start;
            (1usize.saturating_sub(kr)..self.height.min(self.height + 1 - kr)).map(move |row| {
                (
                    kr * 3 + kc,
                    row * self.width + start,
                    (row + kr - 1) * self.width + start + kc - 1,
                    len,
                )
            })
        })
    }

    fn gather(&self, source: &[f32]) -> Vec<f32> {
        let mut output = vec![0.0; 9 * source.len()];
        for (src, dst) in source
            .chunks_exact(self.cells)
            .zip(output.chunks_exact_mut(9 * self.cells))
        {
            for (offset, row, shifted, len) in self.valid_rows() {
                let start = offset * self.cells + row;
                dst[start..start + len].copy_from_slice(&src[shifted..shifted + len]);
            }
        }
        output
    }

    fn scatter(&self, source: &[f32], output: &mut [f32]) {
        for (src, dst) in source
            .chunks_exact(9 * self.cells)
            .zip(output.chunks_exact_mut(self.cells))
        {
            for (offset, row, shifted, len) in self.valid_rows() {
                let start = offset * self.cells + row;
                for (y, &x) in dst[shifted..shifted + len]
                    .iter_mut()
                    .zip(&src[start..start + len])
                {
                    *y += x;
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub(super) fn conv(
    height: usize,
    width: usize,
    inputs: &[f32],
    weights: &[f32],
    channels: usize,
) -> Vec<f32> {
    let cells = height * width;
    let columns = Columns {
        height,
        width,
        cells,
    }
    .gather(inputs);
    let mut output = vec![0.0; channels * cells];
    gemm(
        (weights, false),
        (&columns, false),
        [channels, cells, 9 * inputs.len() / cells],
        &mut output,
        0.0,
    );
    output
}

#[cfg(target_os = "macos")]
pub(super) fn conv_backward(
    height: usize,
    width: usize,
    input: &[f32],
    weight: &[f32],
    dy: &[f32],
    dx: &mut [f32],
    dw: &mut [f32],
) {
    let cells = height * width;
    let c = dy.len() / cells;
    let kernel = 9 * input.len() / cells;
    let transform = Columns {
        height,
        width,
        cells,
    };
    let mut columns = transform.gather(input);
    // Masked offsets in columns are exactly zero, so the corresponding weight
    // gradients stay zero, independent of their stored placeholder values.
    gemm((dy, false), (&columns, true), [c, kernel, cells], dw, 1.0);
    gemm(
        (weight, true),
        (dy, false),
        [kernel, cells, c],
        &mut columns,
        0.0,
    );
    transform.scatter(&columns, dx);
}
