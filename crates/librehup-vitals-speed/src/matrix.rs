// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::array;
use std::ops::{Add, Index, IndexMut, Mul, Sub};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Matrix<const R: usize, const C: usize>([[f64; C]; R]);

impl<const R: usize, const C: usize> Matrix<R, C> {
    pub(crate) const ZERO: Self = Self([[0.0; C]; R]);

    pub(crate) fn from_fn(entry: impl Fn(usize, usize) -> f64) -> Self {
        Self(array::from_fn(|row| {
            array::from_fn(|column| entry(row, column))
        }))
    }

    pub(crate) fn transposed(&self) -> Matrix<C, R> {
        Matrix::from_fn(|row, column| self[(column, row)])
    }

    pub(crate) fn is_finite(&self) -> bool {
        self.0.iter().flatten().all(|entry| entry.is_finite())
    }

    fn combined(&self, other: &Self, entry: impl Fn(f64, f64) -> f64) -> Self {
        Self::from_fn(|row, column| entry(self[(row, column)], other[(row, column)]))
    }
}

impl<const N: usize> Matrix<N, N> {
    pub(crate) fn diagonal(entries: [f64; N]) -> Self {
        Self::from_fn(|row, column| if row == column { entries[row] } else { 0.0 })
    }

    pub(crate) fn identity() -> Self {
        Self::diagonal([1.0; N])
    }

    pub(crate) fn symmetrized(&self) -> Self {
        (*self + self.transposed()) * 0.5
    }

    pub(crate) fn inverse(&self) -> Option<Self> {
        let mut left = *self;
        let mut right = Self::identity();
        for pivot in 0..N {
            let best = (pivot..N).rev().max_by(|&first, &second| {
                left[(first, pivot)]
                    .abs()
                    .total_cmp(&left[(second, pivot)].abs())
            })?;
            if left[(best, pivot)] == 0.0 {
                return None;
            }
            left.0.swap(pivot, best);
            right.0.swap(pivot, best);
            let scale = left[(pivot, pivot)].recip();
            for column in 0..N {
                left[(pivot, column)] *= scale;
                right[(pivot, column)] *= scale;
            }
            for row in (0..N).filter(|&row| row != pivot) {
                let factor = left[(row, pivot)];
                for column in 0..N {
                    left[(row, column)] -= factor * left[(pivot, column)];
                    right[(row, column)] -= factor * right[(pivot, column)];
                }
            }
        }
        Some(right)
    }

    pub(crate) fn conditioned_on<const M: usize>(
        &self,
        sensitivity: &Matrix<M, N>,
        noise: &Matrix<M, M>,
    ) -> Option<Conditioning<N, M>> {
        let cross_covariance = *self * sensitivity.transposed();
        let gain = cross_covariance * (*sensitivity * cross_covariance + *noise).inverse()?;
        let kept = Self::identity() - gain * *sensitivity;
        let covariance = kept * *self * kept.transposed() + gain * *noise * gain.transposed();
        Some(Conditioning { gain, covariance })
    }
}

impl<const N: usize> Matrix<N, 1> {
    pub(crate) const fn column(entries: [f64; N]) -> Self {
        let mut column = [[0.0; 1]; N];
        let mut row = 0;
        while row < N {
            column[row][0] = entries[row];
            row += 1;
        }
        Self(column)
    }
}

pub(crate) struct Conditioning<const N: usize, const M: usize> {
    pub gain: Matrix<N, M>,
    pub covariance: Matrix<N, N>,
}

impl<const R: usize, const C: usize> Index<(usize, usize)> for Matrix<R, C> {
    type Output = f64;

    fn index(&self, (row, column): (usize, usize)) -> &f64 {
        &self.0[row][column]
    }
}

impl<const R: usize, const C: usize> IndexMut<(usize, usize)> for Matrix<R, C> {
    fn index_mut(&mut self, (row, column): (usize, usize)) -> &mut f64 {
        &mut self.0[row][column]
    }
}

impl<const R: usize, const C: usize> Add for Matrix<R, C> {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        self.combined(&other, |left, right| left + right)
    }
}

impl<const R: usize, const C: usize> Sub for Matrix<R, C> {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        self.combined(&other, |left, right| left - right)
    }
}

impl<const R: usize, const C: usize> Mul<f64> for Matrix<R, C> {
    type Output = Self;

    fn mul(self, factor: f64) -> Self {
        Self::from_fn(|row, column| self[(row, column)] * factor)
    }
}

impl<const R: usize, const K: usize, const C: usize> Mul<Matrix<K, C>> for Matrix<R, K> {
    type Output = Matrix<R, C>;

    fn mul(self, other: Matrix<K, C>) -> Matrix<R, C> {
        let mut product = Matrix::<R, C>::ZERO;
        for row in 0..R {
            for inner in 0..K {
                let factor = self[(row, inner)];
                if factor == 0.0 {
                    continue;
                }
                for column in 0..C {
                    product[(row, column)] += factor * other[(inner, column)];
                }
            }
        }
        product
    }
}
