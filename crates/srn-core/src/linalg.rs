//! 소규모 밀집행렬 수치 해법. 외부 수치 크레이트 없이 자체 구현해
//! WASM 크기를 최소로 유지한다. 강의 규모(수십~수천 상태)에 맞춘 구현이다.

/// GTH(Grassmann–Taksar–Heyman) 알고리즘으로 정상분포 πQ = 0, Σπ = 1을 구한다.
/// Q는 행의 합이 0인 생성행렬. 기약이 아닌 경우에도 하나의 정상분포를 반환한다.
pub fn gth_stationary(q: &[Vec<f64>]) -> Result<Vec<f64>, String> {
    let n = q.len();
    if n == 0 {
        return Ok(Vec::new());
    }
    if n == 1 {
        return Ok(vec![1.0]);
    }
    // A = Q^T 를 열 기준으로 소거한다. A의 열 합은 0이다.
    let mut a: Vec<Vec<f64>> = (0..n).map(|j| (0..n).map(|i| q[i][j]).collect()).collect();
    for k in 0..n - 1 {
        // 대각 보정: 소거 중인 열 k의 대각값을 (아래 삼각 부분 합의 음수)로 교체한다.
        let below: f64 = a[k + 1..].iter().map(|row| row[k]).sum();
        a[k][k] = -below;
        let d = a[k][k];
        if d.abs() < 1e-14 {
            if below.abs() > 1e-12 {
                return Err("정상분포 계산이 수치적으로 불안정합니다".into());
            }
            continue; // 이 열은 이미 0: 소거할 것이 없다
        }
        for i in k + 1..n {
            let f = a[i][k] / d;
            if f == 0.0 {
                continue;
            }
            let row_k = a[k].clone();
            for j in k + 1..n {
                a[i][j] -= f * row_k[j];
            }
        }
    }
    // 역대입: x[n-1] = 1, 위쪽으로 올라간 뒤 정규화.
    let mut x = vec![0.0; n];
    x[n - 1] = 1.0;
    for i in (0..n - 1).rev() {
        let mut s = 0.0;
        for j in i + 1..n {
            s += a[i][j] * x[j];
        }
        let d = a[i][i];
        if d.abs() < 1e-14 {
            if s.abs() > 1e-9 {
                return Err("정상분포 계산이 수치적으로 불안정합니다".into());
            }
            x[i] = 0.0;
        } else {
            x[i] = -s / d;
        }
    }
    for v in &x {
        if *v < -1e-9 {
            return Err("정상분포에 음의 확률이 나왔습니다".into());
        }
    }
    for v in x.iter_mut() {
        if *v < 0.0 {
            *v = 0.0;
        }
    }
    let sum: f64 = x.iter().sum();
    if sum <= 0.0 || !sum.is_finite() {
        return Err("정상분포를 정규화할 수 없습니다".into());
    }
    for v in x.iter_mut() {
        *v /= sum;
    }
    Ok(x)
}

/// 부분 피벗 가우스 소거로 Ax = b를 푼다. a와 b는 파괴적으로 변경된다.
pub fn gaussian_solve(a: &mut [Vec<f64>], b: &mut [f64]) -> Result<Vec<f64>, String> {
    if a.is_empty() {
        return Ok(Vec::new());
    }
    let mut rhs: Vec<Vec<f64>> = vec![b.to_vec()];
    let xs = gaussian_solve_multi(a, &mut rhs)?;
    Ok(xs.into_iter().next().unwrap())
}

/// 여러 우변을 함께 소거한다. rhs는 우변 벡터 k개(각 길이 n).
/// 반환값은 k개의 해 벡터다. a와 rhs는 파괴적으로 변경된다.
pub fn gaussian_solve_multi(
    a: &mut [Vec<f64>],
    rhs: &mut Vec<Vec<f64>>,
) -> Result<Vec<Vec<f64>>, String> {
    let n = a.len();
    if n == 0 {
        return Ok(vec![vec![]; rhs.len()]);
    }
    let k = rhs.len();
    // 열 우선 우변을 행 우선으로 바꿔 소거 연산을 단순화한다: rows[i] = [b_0[i], ..., b_{k-1}[i]]
    let mut rows: Vec<Vec<f64>> = vec![vec![0.0; k]; n];
    for (c, col) in rhs.iter().enumerate() {
        if col.len() != n {
            return Err("가우스 소거 우변 크기가 맞지 않습니다".into());
        }
        for (i, &v) in col.iter().enumerate() {
            rows[i][c] = v;
        }
    }
    for c in 0..n {
        let mut piv = c;
        let mut best = a[c][c].abs();
        for i in c + 1..n {
            let v = a[i][c].abs();
            if v > best {
                best = v;
                piv = i;
            }
        }
        if best < 1e-13 {
            return Err("연립방정식이 특이합니다(해가 유일하지 않거나 없습니다)".into());
        }
        if piv != c {
            a.swap(c, piv);
        }
        rows.swap(c, piv);
        let akk = a[c][c];
        for i in c + 1..n {
            let f = a[i][c] / akk;
            if f == 0.0 {
                continue;
            }
            for j in c..n {
                a[i][j] -= f * a[c][j];
            }
            let row_c = rows[c].clone();
            for (x, &rc) in rows[i].iter_mut().zip(row_c.iter()) {
                *x -= f * rc;
            }
        }
    }
    let mut xs: Vec<Vec<f64>> = vec![vec![0.0; n]; k];
    for i in (0..n).rev() {
        for c in 0..k {
            let mut s = rows[i][c];
            for j in i + 1..n {
                s -= a[i][j] * xs[c][j];
            }
            xs[c][i] = s / a[i][i];
        }
    }
    Ok(xs)
}
