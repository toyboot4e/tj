// verification-helper: PROBLEM https://judge.yosupo.jp/problem/point_add_range_sum
#include "lib/fenwick_tree.hpp"
#include <cstdio>

int main() {
    int n, q;
    if (std::scanf("%d %d", &n, &q) != 2) return 1;
    FenwickTree<long long> tree(n);
    for (int i = 0; i < n; i++) {
        int a;
        if (std::scanf("%d", &a) != 1) return 1;
        tree.add(i, a);
    }
    while (q--) {
        int t, a, b;
        if (std::scanf("%d %d %d", &t, &a, &b) != 3) return 1;
        if (t == 0) tree.add(a, b);
        else std::printf("%lld\n", tree.sum(b) - tree.sum(a));
    }
}
