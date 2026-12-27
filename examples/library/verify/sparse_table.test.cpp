// verification-helper: PROBLEM https://judge.yosupo.jp/problem/staticrmq
#include "lib/sparse_table.hpp"
#include <cstdio>

int main() {
    int n, q;
    if (std::scanf("%d %d", &n, &q) != 2) return 1;
    std::vector<int> a(n);
    for (int &x : a) {
        if (std::scanf("%d", &x) != 1) return 1;
    }
    SparseTable<int> table(a);
    while (q--) {
        int l, r;
        if (std::scanf("%d %d", &l, &r) != 2) return 1;
        std::printf("%d\n", table.min(l, r));
    }
}
