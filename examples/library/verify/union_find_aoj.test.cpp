// verification-helper: PROBLEM https://onlinejudge.u-aizu.ac.jp/problems/DSL_1_A
#include "lib/union_find.hpp"
#include <cstdio>

int main() {
    int n, q;
    if (std::scanf("%d %d", &n, &q) != 2) return 1;
    UnionFind uf(n);
    while (q--) {
        int t, x, y;
        if (std::scanf("%d %d %d", &t, &x, &y) != 3) return 1;
        if (t == 0) uf.unite(x, y);
        else std::printf("%d\n", uf.find(x) == uf.find(y));
    }
}
