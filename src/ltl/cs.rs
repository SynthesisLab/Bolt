//! Characteristic sequence of an LTL formula
//! and related operators.
//!
//! A characteristic sequence is stored as a *lasso*: a prefix (stem) followed
//! by a cycle that is repeated forever.
//!
//! - If `cycle_len > 0`, the trace is an infinite, ultimately periodic trace
//!   `prefix · cycle^ω`, and operators follow the semantics of LTL.
//! - If `cycle_len == 0`, the trace is the finite trace `prefix`, and operators
//!   follow the semantics of LTLf. Indeed, an empty cycle contributes only
//!   `false` bits, so the lasso computations below specialize exactly to the
//!   finite-trace computations (with strong next), and weak next is handled
//!   separately.
use std::{
    fmt::{Debug, Display},
    ops::{BitAnd, BitOr, BitXor, Not},
};

/// Characteristic sequence of an LTL formula on a (finite or lasso) trace.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CharSeq {
    prefix: u64,
    cycle: u64,
    prefix_len: u8,
    cycle_len: u8,
}

#[inline]
fn restrict_to_first_k_bits(x: u64, k: u8) -> u64 {
    // Edge case: shifting 1u64 by 64 gives 1 in release mode, and panics in debug mode.
    if k < 64 { x & ((1u64 << k) - 1) } else { x }
}

#[inline]
fn all_true_u64(k: u8) -> u64 {
    if k < 64 { (1u64 << k) - 1 } else { !0 }
}

/// Finite-trace Until on bit vectors of length < 128 (bit i is position i).
#[inline]
fn until_u128(mut x: u128, mut y: u128) -> u128 {
    y |= x & (y >> 1);
    x &= x >> 1;
    y |= x & (y >> 2);
    x &= x >> 2;
    y |= x & (y >> 4);
    x &= x >> 4;
    y |= x & (y >> 8);
    x &= x >> 8;
    y |= x & (y >> 16);
    x &= x >> 16;
    y |= x & (y >> 32);
    x &= x >> 32;
    y |= x & (y >> 64);
    y
}

impl CharSeq {
    #[inline]
    fn map2(self, rhs: Self, f: impl Fn(u64, u64) -> u64) -> Self {
        debug_assert_eq!(self.prefix_len, rhs.prefix_len);
        debug_assert_eq!(self.cycle_len, rhs.cycle_len);
        CharSeq {
            prefix: restrict_to_first_k_bits(f(self.prefix, rhs.prefix), self.prefix_len),
            cycle: restrict_to_first_k_bits(f(self.cycle, rhs.cycle), self.cycle_len),
            prefix_len: self.prefix_len,
            cycle_len: self.cycle_len,
        }
    }
}

impl Not for CharSeq {
    type Output = Self;

    fn not(self) -> Self::Output {
        CharSeq {
            prefix: restrict_to_first_k_bits(!self.prefix, self.prefix_len),
            cycle: restrict_to_first_k_bits(!self.cycle, self.cycle_len),
            ..self
        }
    }
}

impl BitOr for CharSeq {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        self.map2(rhs, |x, y| x | y)
    }
}

impl BitAnd for CharSeq {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        self.map2(rhs, |x, y| x & y)
    }
}

impl BitXor for CharSeq {
    type Output = Self;

    fn bitxor(self, rhs: Self) -> Self::Output {
        self.map2(rhs, |x, y| x ^ y)
    }
}

impl CharSeq {
    /// Number of represented positions (prefix and one copy of the cycle).
    pub fn len(&self) -> usize {
        self.prefix_len as usize + self.cycle_len as usize
    }

    /// Whether the underlying trace is infinite (lasso-shaped).
    pub fn is_lasso(&self) -> bool {
        self.cycle_len > 0
    }

    /// Whether the formula accepts the trace,
    /// i.e. it is true starting from the first position.
    #[inline]
    pub(crate) fn accepts(&self) -> bool {
        if self.prefix_len > 0 {
            (self.prefix & 1) == 1
        } else {
            (self.cycle & 1) == 1
        }
    }

    /// Boolean implication operator (->)
    #[inline]
    pub(crate) fn implies(self, rhs: Self) -> Self {
        self.map2(rhs, |x, y| !x | y)
    }

    /// Boolean equivalence operator (<->)
    #[inline]
    pub(crate) fn equiv(self, rhs: Self) -> Self {
        self.map2(rhs, |x, y| !(x ^ y))
    }

    /// Next operator, shifting the lasso by one position.
    /// On a finite trace (empty cycle), this is the strong next.
    #[inline]
    fn next(mut self) -> Self {
        let out_bit = self.cycle & 1;
        if self.prefix_len > 0 {
            self.prefix >>= 1;
            self.prefix |= out_bit << (self.prefix_len - 1);
        }
        if self.cycle_len > 0 {
            self.cycle >>= 1;
            self.cycle |= out_bit << (self.cycle_len - 1);
        }
        self
    }

    /// LTL (strong) Next operator (X[!]).
    /// On infinite traces, strong and weak next coincide.
    #[inline]
    pub(crate) fn strong_next(self) -> Self {
        self.next()
    }

    /// LTL (weak) Next operator (X).
    /// On infinite traces, strong and weak next coincide.
    #[inline]
    pub(crate) fn weak_next(self) -> Self {
        if self.cycle_len == 0 {
            let mut s = self.next();
            if s.prefix_len > 0 {
                s.prefix |= 1u64 << (s.prefix_len - 1);
            }
            s
        } else {
            self.next()
        }
    }

    /// LTL Globally operator (G)
    #[inline]
    pub(crate) fn globally(self) -> Self {
        self.not().finally().not()
    }

    /// LTL Finally operator (F)
    #[inline]
    pub(crate) fn finally(self) -> Self {
        if self.cycle != 0 {
            // Some position of the cycle holds, and it is reachable from everywhere.
            CharSeq {
                prefix: all_true_u64(self.prefix_len),
                cycle: all_true_u64(self.cycle_len),
                ..self
            }
        } else {
            let mut x = self.prefix;
            x |= x >> 1;
            x |= x >> 2;
            x |= x >> 4;
            x |= x >> 8;
            x |= x >> 16;
            x |= x >> 32;
            CharSeq { prefix: x, ..self }
        }
    }

    /// LTL Until operator (U)
    #[inline]
    pub(crate) fn until(self, rhs: Self) -> Self {
        debug_assert_eq!(self.prefix_len, rhs.prefix_len);
        debug_assert_eq!(self.cycle_len, rhs.cycle_len);
        let (pl, cl) = (self.prefix_len, self.cycle_len);
        // Cycle: unroll the cycle twice and compute the finite Until on it.
        // A witness can always be found within two copies of the cycle.
        let c1 = self.cycle as u128 | (self.cycle as u128) << cl;
        let c2 = rhs.cycle as u128 | (rhs.cycle as u128) << cl;
        let cycle = restrict_to_first_k_bits(until_u128(c1, c2) as u64, cl);
        // Prefix: append the value at the first cycle position, then compute the finite Until.
        let exit_bit = cycle & 1;
        let p1 = self.prefix as u128;
        let p2 = rhs.prefix as u128 | (exit_bit as u128) << pl;
        let prefix = restrict_to_first_k_bits(until_u128(p1, p2) as u64, pl);
        CharSeq {
            prefix,
            cycle,
            prefix_len: pl,
            cycle_len: cl,
        }
    }

    /// LTL Release operator (R)
    #[inline]
    pub(crate) fn release(self, rhs: Self) -> Self {
        self.not().until(rhs.not()).not()
    }

    /// Builds a characteristic sequence from the values on the prefix and on the cycle.
    /// An empty cycle denotes a finite trace.
    pub fn from_lasso(
        prefix: impl IntoIterator<Item = bool>,
        cycle: impl IntoIterator<Item = bool>,
    ) -> Self {
        let (prefix, prefix_len) = u64_and_len_from_iter(prefix);
        let (cycle, cycle_len) = u64_and_len_from_iter(cycle);
        CharSeq {
            prefix,
            cycle,
            prefix_len,
            cycle_len,
        }
    }
}

impl Debug for CharSeq {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self}")
    }
}

impl Display for CharSeq {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for i in 0..self.prefix_len {
            write!(f, "{}", (self.prefix >> i) & 1)?;
        }
        if self.cycle_len > 0 {
            write!(f, "(")?;
            for i in 0..self.cycle_len {
                write!(f, "{}", (self.cycle >> i) & 1)?;
            }
            write!(f, ")^w")?;
        }
        Ok(())
    }
}

fn u64_and_len_from_iter(iter: impl IntoIterator<Item = bool>) -> (u64, u8) {
    let mut x: u64 = 0;
    let mut len: u8 = 0;
    iter.into_iter().enumerate().for_each(|(i, b)| {
        if i >= 64 {
            panic!("Trace is too long! (max len 64)");
        }
        if b {
            x |= 1 << i;
        }
        len += 1;
    });
    (x, len)
}

/// Builds the characteristic sequence of a finite trace.
impl FromIterator<bool> for CharSeq {
    fn from_iter<T: IntoIterator<Item = bool>>(iter: T) -> Self {
        CharSeq::from_lasso(iter, std::iter::empty())
    }
}

#[cfg(test)]
mod tests {
    use rand::{Rng, rng};

    use super::*;

    #[allow(non_snake_case)]
    pub(crate) fn X(phi: CharSeq) -> CharSeq {
        phi.weak_next()
    }

    #[allow(non_snake_case)]
    pub(crate) fn X_s(phi: CharSeq) -> CharSeq {
        phi.strong_next()
    }

    #[allow(non_snake_case)]
    pub(crate) fn G(phi: CharSeq) -> CharSeq {
        phi.globally()
    }

    #[allow(non_snake_case)]
    pub(crate) fn F(phi: CharSeq) -> CharSeq {
        phi.finally()
    }

    #[allow(non_snake_case)]
    pub(crate) fn U(phi: CharSeq, psi: CharSeq) -> CharSeq {
        phi.until(psi)
    }

    #[allow(non_snake_case)]
    pub(crate) fn R(phi: CharSeq, psi: CharSeq) -> CharSeq {
        phi.release(psi)
    }

    fn random_seq_with_len(prefix_len: u8, cycle_len: u8, rng: &mut impl Rng) -> CharSeq {
        CharSeq {
            prefix: restrict_to_first_k_bits(rng.random(), prefix_len),
            cycle: restrict_to_first_k_bits(rng.random(), cycle_len),
            prefix_len,
            cycle_len,
        }
    }

    /// Random lengths: finite traces (empty cycle) one third of the time,
    /// lassos otherwise. Lengths go up to 64, so 64-bit edge cases are covered.
    fn random_lengths(rng: &mut impl Rng) -> (u8, u8) {
        if rng.random_range(0..3) == 0 {
            (rng.random_range(1..=64), 0)
        } else {
            (rng.random_range(0..=64), rng.random_range(1..=64))
        }
    }

    fn random_pair() -> (CharSeq, CharSeq) {
        let mut rng = rng();
        let (pl, cl) = random_lengths(&mut rng);
        (
            random_seq_with_len(pl, cl, &mut rng),
            random_seq_with_len(pl, cl, &mut rng),
        )
    }

    fn random_seq() -> CharSeq {
        let mut rng = rng();
        let (pl, cl) = random_lengths(&mut rng);
        random_seq_with_len(pl, cl, &mut rng)
    }

    fn all_true(x: &CharSeq) -> CharSeq {
        CharSeq {
            prefix: all_true_u64(x.prefix_len),
            cycle: all_true_u64(x.cycle_len),
            ..*x
        }
    }

    // ---------- Reference semantics ----------
    //
    // Positions 0..p+q of the lasso; the successor of the last position is
    // the first cycle position p (lasso), or there is no successor (finite).

    fn bits(x: &CharSeq) -> Vec<bool> {
        (0..x.prefix_len)
            .map(|i| (x.prefix >> i) & 1 == 1)
            .chain((0..x.cycle_len).map(|i| (x.cycle >> i) & 1 == 1))
            .collect()
    }

    fn succ(x: &CharSeq, i: usize) -> Option<usize> {
        let (p, q) = (x.prefix_len as usize, x.cycle_len as usize);
        if i + 1 < p + q {
            Some(i + 1)
        } else if q > 0 {
            Some(p)
        } else {
            None
        }
    }

    fn ref_next(x: &CharSeq, weak: bool) -> Vec<bool> {
        let b = bits(x);
        (0..b.len())
            .map(|i| succ(x, i).map_or(weak, |j| b[j]))
            .collect()
    }

    /// Least fixpoint of y = b | (a & X y).
    fn ref_until(x: &CharSeq, y: &CharSeq) -> Vec<bool> {
        let (a, b) = (bits(x), bits(y));
        let mut r = vec![false; a.len()];
        for _ in 0..=a.len() {
            for i in (0..a.len()).rev() {
                let next = succ(x, i).is_some_and(|j| r[j]);
                r[i] = b[i] || (a[i] && next);
            }
        }
        r
    }

    #[test]
    fn matches_reference_semantics() {
        for _ in 0..2000 {
            let (x, y) = random_pair();
            assert_eq!(bits(&X(x)), ref_next(&x, true), "X {x}");
            assert_eq!(bits(&X_s(x)), ref_next(&x, false), "X[!] {x}");
            assert_eq!(bits(&U(x, y)), ref_until(&x, &y), "{x} U {y}");
            assert_eq!(bits(&F(x)), ref_until(&all_true(&x), &x), "F {x}");
        }
    }

    #[test]
    fn small_lasso_examples() {
        // a = 0 (01)^w: F a holds everywhere, G a nowhere, G F a everywhere.
        let a = CharSeq::from_lasso([false], [false, true]);
        assert_eq!(bits(&F(a)), vec![true, true, true]);
        assert_eq!(bits(&G(a)), vec![false, false, false]);
        assert_eq!(bits(&G(F(a))), vec![true, true, true]);
        // X a: positions 0, 1, 2 see a at positions 1, 2, 1.
        assert_eq!(bits(&X(a)), vec![false, true, false]);
        assert!(!a.accepts());
        assert!(X(X(a)).accepts());
        // Empty prefix.
        let b = CharSeq::from_lasso([], [true, false]);
        assert!(b.accepts());
        assert!(!X(b).accepts());
        assert!(!G(b).accepts());
        // Finite trace: weak vs strong next at the last position.
        let c: CharSeq = [false, false].into_iter().collect();
        assert_eq!(bits(&X(c)), vec![false, true]);
        assert_eq!(bits(&X_s(c)), vec![false, false]);
    }

    #[test]
    fn phi_and_not_phi_is_zero() {
        for _ in 0..100 {
            let x = random_seq();
            assert_eq!((x & !x).prefix, 0);
            assert_eq!((x & !x).cycle, 0);
        }
    }

    #[test]
    fn phi_or_not_phi_is_true() {
        for _ in 0..100 {
            let x = random_seq();
            assert_eq!(x | !x, all_true(&x));
        }
    }

    #[test]
    fn not_is_involutive() {
        for _ in 0..100 {
            let x = random_seq();
            assert_eq!(x, !!x);
        }
    }

    #[test]
    fn and_is_idempotent() {
        for _ in 0..100 {
            let x = random_seq();
            assert_eq!(x & x, x);
        }
    }

    #[test]
    fn or_is_idempotent() {
        for _ in 0..100 {
            let x = random_seq();
            assert_eq!(x | x, x);
        }
    }

    #[test]
    /// Test "De Morgan" identities for LTL operators
    fn de_morgan_or_and() {
        for _ in 0..100 {
            let (x1, x2) = random_pair();
            assert_eq!(!(x1 | x2), !x1 & !x2);
        }
    }

    #[test]
    /// Test "De Morgan" identities for LTL operators
    fn de_morgan_f_g() {
        for _ in 0..100 {
            let x = random_seq();
            assert_eq!(!F(x), G(!x));
        }
    }

    #[test]
    fn ff_is_f() {
        for _ in 0..100 {
            let x = random_seq();
            assert_eq!(F(F(x)), F(x));
        }
    }

    #[test]
    fn f_as_phi_or_x_f_phi() {
        for _ in 0..100 {
            let x = random_seq();
            assert_eq!(F(x), x | X_s(F(x)));
        }
    }

    #[test]
    fn and_distributes_g() {
        for _ in 0..100 {
            let (x, y) = random_pair();
            assert_eq!(G(x & y), G(x) & G(y));
        }
    }

    #[test]
    fn or_distributes_f() {
        for _ in 0..100 {
            let (x, y) = random_pair();
            assert_eq!(F(x | y), F(x) | F(y));
        }
    }

    #[test]
    fn gg_is_g() {
        for _ in 0..100 {
            let x = random_seq();
            assert_eq!(G(G(x)), G(x));
        }
    }

    #[test]
    fn expand_u() {
        for _ in 0..100 {
            let (x, y) = random_pair();
            assert_eq!(U(x, y), y | (x & X_s(U(x, y))));
        }
    }

    #[test]
    fn expand_r() {
        for _ in 0..100 {
            let (x, y) = random_pair();
            assert_eq!(R(x, y), y & (x | X(R(x, y))));
        }
    }

    #[test]
    fn r_dual_u() {
        for _ in 0..100 {
            let (x, y) = random_pair();
            assert_eq!(R(x, y), !(U(!x, !y)));
        }
    }

    #[test]
    fn x_implies_x() {
        for _ in 0..100 {
            let x = random_seq();
            assert_eq!(x.implies(x), all_true(&x));
        }
    }

    #[test]
    fn implies_def() {
        for _ in 0..100 {
            let (x, y) = random_pair();
            assert_eq!(x.implies(y), x.not() | y);
        }
    }

    #[test]
    fn x_equiv_x() {
        for _ in 0..100 {
            let x = random_seq();
            assert_eq!(x.equiv(x), all_true(&x));
        }
    }

    #[test]
    fn equiv_def() {
        for _ in 0..100 {
            let (x, y) = random_pair();
            assert_eq!(x.equiv(y), x.implies(y) & y.implies(x));
        }
    }

    #[test]
    fn lasso_strong_and_weak_next_coincide() {
        let mut rng = rng();
        for _ in 0..100 {
            let x = random_seq_with_len(rng.random_range(0..=64), rng.random_range(1..=64), &mut rng);
            assert_eq!(X(x), X_s(x));
        }
    }
}
