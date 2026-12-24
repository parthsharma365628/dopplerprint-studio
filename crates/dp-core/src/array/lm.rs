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
    let mut normal = vec![0.0; n * n];
    for _ in 0..iterations.max(1) {
        let mut jac = Vec::with_capacity(n);
        for k in 0..n {
            const STEP: f64 = 1e-5;
            let mut y = x.clone();
            y[k] += STEP;
            jac.push(f(&y).iter().zip(&r).map(|(a, b)| (a - b) / STEP).collect::<Vec<_>>());
        }
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(p, q)| p * q).sum::<f64>();
        for i in 0..n {
            for j in 0..=i {
                let v = dot(&jac[i], &jac[j]);
                (normal[i * n + j], normal[j * n + i]) = (v, v);
            }
        }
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
    Fit { x, residuals: r, cost, normal }
}
