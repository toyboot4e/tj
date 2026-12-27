#pragma once
#include <algorithm>
#include <utility>
#include <vector>

template <class T> struct SparseTable {
    explicit SparseTable(std::vector<T> values) : table{std::move(values)} {
        for (int width = 1; 2 * width <= int(table[0].size()); width *= 2) {
            const auto &last = table.back();
            std::vector<T> next(last.size() - width);
            for (int i = 0; i < int(next.size()); i++) next[i] = std::min(last[i], last[i + width]);
            table.push_back(std::move(next));
        }
    }

    /// The minimum of the elements in `[l, r)`, which must not be empty.
    T min(int l, int r) const {
        int k = 0;
        while ((2 << k) <= r - l) k++;
        return std::min(table[k][l], table[k][r - (1 << k)]);
    }

  private:
    std::vector<std::vector<T>> table;
};
