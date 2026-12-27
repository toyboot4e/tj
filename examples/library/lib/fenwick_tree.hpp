#pragma once
#include <vector>

template <class T> struct FenwickTree {
    explicit FenwickTree(int n) : data(n + 1) {}

    void add(int i, T x) {
        for (i++; i < int(data.size()); i += i & -i) data[i] += x;
    }

    /// The sum of the first `r` elements.
    T sum(int r) const {
        T result{};
        for (; r > 0; r -= r & -r) result += data[r];
        return result;
    }

  private:
    std::vector<T> data;
};
