// verification-helper: PROBLEM https://judge.yosupo.jp/problem/zalgorithm
#include "lib/z_algorithm.hpp"
#include <cstdio>
#include <iostream>

int main() {
    std::string s;
    std::cin >> s;
    for (int z : z_algorithm(s)) std::printf("%d ", z);
}
