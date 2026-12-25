//! Small dense least squares: Levenberg-Marquardt with a forward-difference Jacobian.

/// Lower Cholesky factor of a positive definite matrix (row-major, n × n).
pub fn cholesky(a: &[f64], n: usize) -> Option<Vec<f64>> {
    let mut l = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..=i {
            let s = a[i * n + j] - (0..j).map(|k| l[i * n + k] * l[j * n + k]).sum::<f64>();
            if i == j {
                if s <= 0.0 || !s.is_finite() {
                    return None;
                }
                l[i * n + i] = s.sqrt();
            } else {
                l[i * n + j] = s / l[j * n + j];
            }
        }
    }
    Some(l)
}

fn solve(l: &[f64], n: usize, b: &[f64]) -> Vec<f64> {
    let mut x = b.to_vec();
    for i in 0..n {
        x[i] = (x[i] - (0..i).map(|k| l[i * n + k] * x[k]).sum::<f64>()) / l[i * n + i];
    }
    for i in (0..n).rev() {
        x[i] = (x[i] - (i + 1..n).map(|k| l[k * n + i] * x[k]).sum::<f64>()) / l[i * n + i];
    }
    x
}

pub fn inverse(a: &[f64], n: usize) -> Option<Vec<f64>> {
    let l = cholesky(a, n)?;
    let mut inv = vec![0.0; n * n];
    for j in 0..n {
        let mut e = vec![0.0; n];
        e[j] = 1.0;
        for (i, v) in solve(&l, n, &e).into_iter().enumerate() {
            inv[i * n + j] = v;
        }
    }
    Some(inv)
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(p, q)| p * q).sum()
}

/// Columns of the forward-difference Jacobian at `x`, where the residuals are `r`.
fn jacobian(f: &impl Fn(&[f64]) -> Vec<f64>, x: &[f64], r: &[f64]) -> Vec<Vec<f64>> {
    const STEP: f64 = 1e-5;
    (0..x.len())
        .map(|k| {
            let mut y = x.to_vec();
            y[k] += STEP;
            f(&y).iter().zip(r).map(|(a, b)| (a - b) / STEP).collect()
        })
        .collect()
}

/// JᵀJ, row-major.
fn product(jac: &[Vec<f64>]) -> Vec<f64> {
    jac.iter().flat_map(|a| jac.iter().map(|b| dot(a, b))).collect()
}

pub struct Fit {
    pub x: Vec<f64>,
    pub residuals: Vec<f64>,
    pub cost: f64,
    /// JᵀJ at the solution.
    pub normal: Vec<f64>,
}

/// Minimises the sum of squares of `f(x)`. Parameters should be scaled to vary by about one.
pub fn minimise(f: impl Fn(&[f64]) -> Vec<f64>, start: Vec<f64>, iterations: usize) -> Fit {
    let n = start.len();
    let square = |r: &[f64]| r.iter().map(|v| v * v).sum::<f64>();
    let (mut x, mut r) = (start.clone(), f(&start));
    let (mut cost, mut damp) = (square(&r), 1e-3);
    for _ in 0..iterations.max(1) {
        let jac = jacobian(&f, &x, &r);
        let normal = product(&jac);
        let grad: Vec<f64> = jac.iter().map(|c| -dot(c, &r)).collect();
        let mut gained = 0.0;
        for _ in 0..12 {
            let mut a = normal.clone();
            (0..n).for_each(|i| a[i * n + i] += damp * (normal[i * n + i] + 1e-9));
            if let Some(l) = cholesky(&a, n) {
                let y: Vec<f64> = x.iter().zip(solve(&l, n, &grad)).map(|(p, d)| p + d.clamp(-30.0, 30.0)).collect();
                let s = f(&y);
                let c = square(&s);
                if c < cost {
                    gained = cost - c;
                    (x, r, cost) = (y, s, c);
                    damp = (damp * 0.2).max(1e-9);
                    break;
                }
            }
            damp *= 6.0;
        }
        if gained < 1e-4 * (1.0 + 1e-3 * cost) {
            break;
        }
    }
    let normal = product(&jacobian(&f, &x, &r));
    Fit { x, residuals: r, cost, normal }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_normal_matrix_belongs_to_the_solution() {
        let f = |x: &[f64]| vec![x[0] * x[0] - 4.0, x[0] * x[1] - 6.0];
        for iterations in [1, 40] {
            let fit = minimise(f, vec![1.0, 1.0], iterations);
            let (x, y) = (fit.x[0], fit.x[1]);
            let want = [4.0 * x * x + y * y, x * y, x * y, x * x];
            assert!(fit.normal.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3), "{:?} {want:?}", fit.normal);
        }
        let fit = minimise(f, vec![1.0, 1.0], 40);
        assert!((fit.x[0] - 2.0).abs() < 1e-6 && (fit.x[1] - 3.0).abs() < 1e-6);
    }
}
