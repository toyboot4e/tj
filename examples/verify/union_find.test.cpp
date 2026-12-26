// verification-helper: PROBLEM https://judge.yosupo.jp/problem/unionfind
#include "lib/union_find.hpp"
#include <cstdio>

int main() {
    int n, q;
    if (std::scanf("%d %d", &n, &q) != 2) return 1;
    UnionFind uf(n);
    while (q--) {
        int t, u, v;
        if (std::scanf("%d %d %d", &t, &u, &v) != 3) return 1;
        if (t == 0) uf.unite(u, v);
        else std::printf("%d\n", uf.find(u) == uf.find(v));
    }
}
