#pragma once
#include <utility>
#include <vector>

/// Lowest common ancestors in a tree whose root is 0 and whose parents have smaller numbers.
struct DoublingLca {
    explicit DoublingLca(const std::vector<int> &parent) : depth(parent.size()), up{parent} {
        int n = parent.size();
        for (int i = 1; i < n; i++) depth[i] = depth[parent[i]] + 1;
        for (int width = 1; width < n; width *= 2) {
            const auto &last = up.back();
            std::vector<int> next(n);
            for (int i = 0; i < n; i++) next[i] = last[last[i]];
            up.push_back(std::move(next));
        }
    }

    int lca(int x, int y) const {
        if (depth[x] < depth[y]) std::swap(x, y);
        for (int k = 0; k < int(up.size()); k++) {
            if ((depth[x] - depth[y]) >> k & 1) x = up[k][x];
        }
        if (x == y) return x;
        for (int k = int(up.size()) - 1; k >= 0; k--) {
            if (up[k][x] != up[k][y]) x = up[k][x], y = up[k][y];
        }
        return up[0][x];
    }

  private:
    std::vector<int> depth;
    std::vector<std::vector<int>> up;
};
