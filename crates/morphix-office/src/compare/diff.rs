//! So khớp hai dãy theo thuật toán Myers (O((N+M)·D)), có cắt phần đầu/cuối giống nhau và giới hạn D
//! để văn bản khác hẳn nhau không ngốn bộ nhớ.

/// Một bước trong kết quả so khớp; chỉ số trỏ vào dãy A hoặc B.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Equal(usize, usize),
    Delete(usize),
    Insert(usize),
}

/// Quá số bước sửa này thì coi phần giữa là thay toàn bộ (xoá hết A, chèn hết B).
/// WHY: vết của Myers tốn O(D²) ô nhớ; 3000 bước ≈ 70 MB là trần hợp lý cho app máy văn phòng.
const MAX_EDITS: usize = 3000;

/// Dãy thao tác biến `a` thành `b`, theo thứ tự xuất hiện.
pub fn diff<T: PartialEq>(a: &[T], b: &[T]) -> Vec<Op> {
    let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let mut ops: Vec<Op> = (0..prefix).map(|i| Op::Equal(i, i)).collect();
    let mid_a = &a[prefix..a.len() - suffix];
    let mid_b = &b[prefix..b.len() - suffix];
    match myers(mid_a, mid_b) {
        Some(middle) => ops.extend(middle.into_iter().map(|op| match op {
            Op::Equal(i, j) => Op::Equal(i + prefix, j + prefix),
            Op::Delete(i) => Op::Delete(i + prefix),
            Op::Insert(j) => Op::Insert(j + prefix),
        })),
        None => {
            ops.extend((0..mid_a.len()).map(|i| Op::Delete(i + prefix)));
            ops.extend((0..mid_b.len()).map(|j| Op::Insert(j + prefix)));
        }
    }
    let a_tail = a.len() - suffix;
    let b_tail = b.len() - suffix;
    ops.extend((0..suffix).map(|k| Op::Equal(a_tail + k, b_tail + k)));
    ops
}

/// Myers thuần; `None` khi số bước sửa vượt `MAX_EDITS`.
fn myers<T: PartialEq>(a: &[T], b: &[T]) -> Option<Vec<Op>> {
    let n = a.len() as isize;
    let m = b.len() as isize;
    if n == 0 {
        return Some((0..b.len()).map(Op::Insert).collect());
    }
    if m == 0 {
        return Some((0..a.len()).map(Op::Delete).collect());
    }
    let max = (n + m) as usize;
    let offset = max as isize + 1;
    let mut v = vec![0isize; 2 * max + 3];
    // trace[d] giữ v[-d..=d] sau bước d.
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut found = None;
    'outer: for d in 0..=max.min(MAX_EDITS) as isize {
        let mut k = -d;
        while k <= d {
            let idx = (k + offset) as usize;
            let mut x = if k == -d || (k != d && v[idx - 1] < v[idx + 1]) {
                v[idx + 1]
            } else {
                v[idx - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[idx] = x;
            if x >= n && y >= m {
                trace.push(v[(offset - d) as usize..=(offset + d) as usize].to_vec());
                found = Some(d);
                break 'outer;
            }
            k += 2;
        }
        trace.push(v[(offset - d) as usize..=(offset + d) as usize].to_vec());
    }
    let d_final = found?;
    let get = |d: isize, k: isize| trace[d as usize][(k + d) as usize];
    let mut ops = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (1..=d_final).rev() {
        let k = x - y;
        let prev_k = if k == -d || (k != d && get(d - 1, k - 1) < get(d - 1, k + 1)) {
            k + 1
        } else {
            k - 1
        };
        let prev_x = get(d - 1, prev_k);
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
            ops.push(Op::Equal(x as usize, y as usize));
        }
        if x == prev_x {
            ops.push(Op::Insert(prev_y as usize));
        } else {
            ops.push(Op::Delete(prev_x as usize));
        }
        x = prev_x;
        y = prev_y;
    }
    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        ops.push(Op::Equal(x as usize, y as usize));
    }
    ops.reverse();
    Some(ops)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Áp `ops` lên `a` phải ra đúng `b`.
    fn check(a: &str, b: &str) {
        let a: Vec<char> = a.chars().collect();
        let b: Vec<char> = b.chars().collect();
        let ops = diff(&a, &b);
        let mut out = Vec::new();
        let (mut ia, mut ib) = (0, 0);
        for op in &ops {
            match *op {
                Op::Equal(i, j) => {
                    assert_eq!((i, j), (ia, ib));
                    assert_eq!(a[i], b[j]);
                    out.push(a[i]);
                    ia += 1;
                    ib += 1;
                }
                Op::Delete(i) => {
                    assert_eq!(i, ia);
                    ia += 1;
                }
                Op::Insert(j) => {
                    assert_eq!(j, ib);
                    out.push(b[j]);
                    ib += 1;
                }
            }
        }
        assert_eq!(out, b);
        assert_eq!(ia, a.len());
    }

    #[test]
    fn reconstructs_target_for_many_cases() {
        for (a, b) in [
            ("", ""),
            ("abc", ""),
            ("", "abc"),
            ("abcabba", "cbabac"),
            ("cộng hoà", "cộng hòa xã"),
            ("the quick brown fox", "a quick red fox jumps"),
            ("aaaa", "aaab"),
        ] {
            check(a, b);
        }
    }

    #[test]
    fn minimal_edit_count() {
        let a: Vec<char> = "abcabba".chars().collect();
        let b: Vec<char> = "cbabac".chars().collect();
        let edits = diff(&a, &b).iter().filter(|o| !matches!(o, Op::Equal(..))).count();
        assert_eq!(edits, 5);
    }

    #[test]
    fn large_inputs_stay_fast() {
        let a: Vec<u32> = (0..20_000).collect();
        let mut b = a.clone();
        b.remove(500);
        b.insert(15_000, 999_999);
        let ops = diff(&a, &b);
        assert_eq!(ops.iter().filter(|o| !matches!(o, Op::Equal(..))).count(), 2);
    }
}
