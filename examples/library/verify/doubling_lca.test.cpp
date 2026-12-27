// verification-helper: PROBLEM https://judge.yosupo.jp/problem/lca
#include "lib/doubling_lca.hpp"
#include <cstdio>

int main() {
    int n, q;
    if (std::scanf("%d %d", &n, &q) != 2) return 1;
    std::vector<int> parent(n);
    for (int i = 1; i < n; i++) {
        if (std::scanf("%d", &parent[i]) != 1) return 1;
    }
    DoublingLca tree(parent);
    while (q--) {
        int u, v;
        if (std::scanf("%d %d", &u, &v) != 2) return 1;
        std::printf("%d\n", tree.lca(u, v));
    }
}
